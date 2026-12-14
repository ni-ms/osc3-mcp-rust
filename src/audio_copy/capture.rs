//! Audio capture for the Audio Copy tab.
//!
//! Capture runs on a device/capture thread and writes mono `f32` samples into a
//! preallocated `rtrb` ring buffer. The UI polls a shared snapshot (level,
//! elapsed, error) without blocking. On stop, samples are drained into a
//! [`super::decode::Clip`] and fed into the same pipeline as uploaded files.
//!
//! Backends:
//! - Selectable cpal input device (cross-platform fallback; works with loopback
//!   devices such as BlackHole).
//! - Native macOS system-output tap via Core Audio process taps (macOS 14.2+).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rtrb::{Producer, RingBuffer};

use super::decode::Clip;

pub const DEFAULT_MAX_SECONDS: usize = 30;
const MIN_MAX_SECONDS: usize = 1;
const MAX_MAX_SECONDS: usize = 300;
const POLL_INTERVAL: Duration = Duration::from_millis(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureSourceId {
    /// A cpal input device identified by its name.
    InputDevice(String),
    /// macOS system output audio via Core Audio process tap.
    #[cfg(target_os = "macos")]
    SystemTap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureSourceInfo {
    pub id: CaptureSourceId,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct CaptureConfig {
    pub source: CaptureSourceId,
    pub max_seconds: usize,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            source: default_source(),
            max_seconds: DEFAULT_MAX_SECONDS,
        }
    }
}

pub fn default_source() -> CaptureSourceId {
    #[cfg(target_os = "macos")]
    {
        if macos_tap::is_available() {
            return CaptureSourceId::SystemTap;
        }
    }
    CaptureSourceId::InputDevice(String::new())
}

/// Sources known without touching any input device. Enumerating inputs makes
/// macOS reconfigure Bluetooth headsets into hands-free (call) mode, which
/// drops playback to low-quality mono, so the editor starts with these and
/// only calls [`list_sources`] when the user opens the source menu.
pub fn initial_sources() -> Vec<CaptureSourceInfo> {
    let mut out = Vec::new();
    #[cfg(target_os = "macos")]
    out.push(CaptureSourceInfo {
        id: CaptureSourceId::SystemTap,
        label: if macos_tap::is_available() {
            "System Audio (macOS Process Tap)".into()
        } else {
            "System Audio (macOS 14.2+ required)".into()
        },
    });
    out.push(CaptureSourceInfo {
        id: CaptureSourceId::InputDevice(String::new()),
        label: "Default input device".into(),
    });
    out
}

/// List selectable capture sources. The cpal default input (if any) is first
/// among input devices so it is easy to pick a mic/loopback.
pub fn list_sources() -> Vec<CaptureSourceInfo> {
    let mut out = Vec::new();
    #[cfg(target_os = "macos")]
    {
        out.push(CaptureSourceInfo {
            id: CaptureSourceId::SystemTap,
            label: if macos_tap::is_available() {
                "System Audio (macOS Process Tap)".into()
            } else {
                "System Audio (macOS 14.2+ required)".into()
            },
        });
    }

    let default_name = cpal_default_input_name();
    let mut names = cpal_input_device_names();
    if let Some(default) = &default_name {
        if let Some(pos) = names.iter().position(|n| n == default) {
            let name = names.remove(pos);
            names.insert(0, name);
        } else {
            names.insert(0, default.clone());
        }
    }
    if names.is_empty() {
        out.push(CaptureSourceInfo {
            id: CaptureSourceId::InputDevice(String::new()),
            label: "Default input device".into(),
        });
    } else {
        for name in names {
            let label = if Some(&name) == default_name.as_ref() {
                format!("{name} (default)")
            } else if is_loopback_name(&name) {
                format!("{name} (loopback)")
            } else {
                name.clone()
            };
            out.push(CaptureSourceInfo {
                id: CaptureSourceId::InputDevice(name),
                label,
            });
        }
    }
    out
}

fn is_loopback_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("blackhole") || n.contains("loopback") || n.contains("soundflower")
}

fn cpal_default_input_name() -> Option<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    host.default_input_device()
        .and_then(|d| d.description().ok().map(|d| d.name().to_string()))
}

fn cpal_input_device_names() -> Vec<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let mut names = Vec::new();
    let Ok(devices) = host.input_devices() else {
        return names;
    };
    for device in devices {
        if let Ok(desc) = device.description() {
            let name = desc.name().to_string();
            if !name.is_empty() && !names.iter().any(|n| n == &name) {
                names.push(name);
            }
        }
    }
    names
}

fn find_cpal_input(name: &str) -> Result<cpal::Device, String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    if name.is_empty() {
        return host
            .default_input_device()
            .ok_or_else(|| "No input device available. Install a loopback device like BlackHole, or connect a microphone.".to_string());
    }
    let devices = host
        .input_devices()
        .map_err(|e| format!("Could not list input devices: {e}"))?;
    for device in devices {
        if let Ok(desc) = device.description() {
            if desc.name() == name {
                return Ok(device);
            }
        }
    }
    Err(format!(
        "Input device \"{name}\" was not found. Pick another source."
    ))
}

#[derive(Clone, Debug)]
pub struct CaptureSnapshot {
    pub frames_captured: usize,
    pub sample_rate: u32,
    pub peak: f32,
    pub error: Option<String>,
    pub done: bool,
    pub max_frames: usize,
}

impl CaptureSnapshot {
    pub fn elapsed_secs(&self) -> f32 {
        let sr = self.sample_rate.max(1) as f32;
        self.frames_captured as f32 / sr
    }

    pub fn max_secs(&self) -> f32 {
        let sr = self.sample_rate.max(1) as f32;
        self.max_frames as f32 / sr
    }
}

struct Shared {
    stop: AtomicBool,
    done: AtomicBool,
    frames: AtomicUsize,
    sample_rate: AtomicU32,
    peak_bits: AtomicU32,
    error: Mutex<Option<String>>,
}

impl Shared {
    fn new(sample_rate: u32) -> Arc<Self> {
        Arc::new(Self {
            stop: AtomicBool::new(false),
            done: AtomicBool::new(false),
            frames: AtomicUsize::new(0),
            sample_rate: AtomicU32::new(sample_rate.max(1)),
            peak_bits: AtomicU32::new(0.0f32.to_bits()),
            error: Mutex::new(None),
        })
    }

    fn set_error(&self, msg: String) {
        if let Ok(mut slot) = self.error.lock() {
            if slot.is_none() {
                *slot = Some(msg);
            }
        }
        self.done.store(true, Ordering::Release);
    }

    fn snapshot(&self, max_frames: usize) -> CaptureSnapshot {
        CaptureSnapshot {
            frames_captured: self.frames.load(Ordering::Relaxed),
            sample_rate: self.sample_rate.load(Ordering::Relaxed).max(1),
            peak: f32::from_bits(self.peak_bits.load(Ordering::Relaxed)),
            error: self.error.lock().ok().and_then(|g| g.clone()),
            done: self.done.load(Ordering::Acquire),
            max_frames,
        }
    }
}

/// Owns a running capture. Dropping stops capture but does not join; call
/// `stop_and_take_clip` for a clean hand-off.
pub struct CaptureHandle {
    shared: Arc<Shared>,
    consumer: Option<rtrb::Consumer<f32>>,
    max_frames: usize,
    source_label: String,
    // Keep the cpal stream alive on macOS/desktop targets where Stream: !Send.
    // We park the owning thread until stop.
    join: Option<std::thread::JoinHandle<()>>,
}

impl CaptureHandle {
    pub fn snapshot(&self) -> CaptureSnapshot {
        self.shared.snapshot(self.max_frames)
    }

    pub fn source_label(&self) -> &str {
        &self.source_label
    }

    pub fn request_stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
    }

    /// Stop capture and drain recorded mono samples into a [`Clip`].
    pub fn stop_and_take_clip(mut self, name: impl Into<String>) -> Result<Clip, String> {
        self.request_stop();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let snapshot = self.shared.snapshot(self.max_frames);
        if let Some(err) = snapshot.error {
            return Err(err);
        }
        let mut consumer = self
            .consumer
            .take()
            .ok_or_else(|| "Capture buffer is unavailable.".to_string())?;
        let available = consumer.slots();
        let mut samples = Vec::with_capacity(available);
        while let Ok(sample) = consumer.pop() {
            samples.push(sample);
        }
        if samples.is_empty() {
            return Err("No audio was captured. Check the selected source and permissions.".into());
        }
        let sample_rate = snapshot.sample_rate.max(1);
        let duration_secs = samples.len() as f32 / sample_rate as f32;
        Ok(Clip {
            side: None,
            samples: Arc::new(samples),
            sample_rate,
            name: name.into(),
            duration_secs,
        })
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.request_stop();
        // Join in drop to keep the stream lifetime clean.
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Start capturing audio from `config`.
pub fn start_capture(config: CaptureConfig) -> Result<CaptureHandle, String> {
    let max_seconds = config.max_seconds.clamp(MIN_MAX_SECONDS, MAX_MAX_SECONDS);
    match config.source {
        CaptureSourceId::InputDevice(name) => start_cpal_input(&name, max_seconds),
        #[cfg(target_os = "macos")]
        CaptureSourceId::SystemTap => macos_tap::start_system_tap(max_seconds),
    }
}

fn start_cpal_input(device_name: &str, max_seconds: usize) -> Result<CaptureHandle, String> {
    use cpal::traits::DeviceTrait;

    let device = find_cpal_input(device_name)?;
    let label = device
        .description()
        .ok()
        .map(|d| d.name().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| {
            if device_name.is_empty() {
                "Default input device".into()
            } else {
                device_name.to_string()
            }
        });
    let supported = device
        .default_input_config()
        .map_err(|e| format!("Could not read input config for \"{label}\": {e}"))?;
    let sample_rate = supported.sample_rate() as u32;
    let channels = supported.channels() as usize;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.config();

    let max_frames = max_seconds.saturating_mul(sample_rate.max(1) as usize);
    let (producer, consumer) = RingBuffer::<f32>::new(max_frames.max(1));
    let shared = Shared::new(sample_rate);
    let thread_shared = shared.clone();
    let thread_label = label.clone();

    let join = std::thread::Builder::new()
        .name("audio-copy-capture".into())
        .spawn(move || {
            let result = build_and_run_cpal_stream(
                device,
                config,
                sample_format,
                channels,
                producer,
                thread_shared.clone(),
                max_frames,
            );
            if let Err(err) = result {
                thread_shared.set_error(err);
            } else {
                thread_shared.done.store(true, Ordering::Release);
            }
            // keep thread alive name context for debugging; nothing else to do
            let _ = thread_label;
        })
        .map_err(|e| format!("Could not start capture thread: {e}"))?;

    Ok(CaptureHandle {
        shared,
        consumer: Some(consumer),
        max_frames,
        source_label: format!("{label} (input)"),
        join: Some(join),
    })
}

fn build_and_run_cpal_stream(
    device: cpal::Device,
    config: cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    channels: usize,
    mut producer: Producer<f32>,
    shared: Arc<Shared>,
    max_frames: usize,
) -> Result<(), String> {
    use cpal::traits::{DeviceTrait, StreamTrait};

    let channels = channels.max(1);
    let stream = match sample_format {
        cpal::SampleFormat::F32 => {
            let err_shared = shared.clone();
            let cb_shared = shared.clone();
            device
                .build_input_stream(
                    config,
                    move |data: &[f32], _| {
                        push_input_samples(data, channels, &mut producer, &cb_shared, max_frames)
                    },
                    move |err| err_shared.set_error(format!("Audio input error: {err}")),
                    None,
                )
                .map_err(|e| format!("Could not open input stream: {e}"))?
        }
        cpal::SampleFormat::I16 => {
            let err_shared = shared.clone();
            let cb_shared = shared.clone();
            device
                .build_input_stream(
                    config,
                    move |data: &[i16], _| {
                        let mut tmp = [0.0f32; 1024];
                        for chunk in data.chunks(1024) {
                            for (dst, &s) in tmp.iter_mut().zip(chunk.iter()) {
                                *dst = s as f32 / i16::MAX as f32;
                            }
                            push_input_samples(
                                &tmp[..chunk.len()],
                                channels,
                                &mut producer,
                                &cb_shared,
                                max_frames,
                            );
                        }
                    },
                    move |err| err_shared.set_error(format!("Audio input error: {err}")),
                    None,
                )
                .map_err(|e| format!("Could not open input stream: {e}"))?
        }
        cpal::SampleFormat::U16 => {
            let err_shared = shared.clone();
            let cb_shared = shared.clone();
            device
                .build_input_stream(
                    config,
                    move |data: &[u16], _| {
                        let mut tmp = [0.0f32; 1024];
                        for chunk in data.chunks(1024) {
                            for (dst, &s) in tmp.iter_mut().zip(chunk.iter()) {
                                *dst = (s as f32 / u16::MAX as f32) * 2.0 - 1.0;
                            }
                            push_input_samples(
                                &tmp[..chunk.len()],
                                channels,
                                &mut producer,
                                &cb_shared,
                                max_frames,
                            );
                        }
                    },
                    move |err| err_shared.set_error(format!("Audio input error: {err}")),
                    None,
                )
                .map_err(|e| format!("Could not open input stream: {e}"))?
        }
        other => return Err(format!("Unsupported input sample format: {other:?}")),
    };

    stream
        .play()
        .map_err(|e| format!("Could not start input stream: {e}"))?;

    while !shared.stop.load(Ordering::Acquire) && !shared.done.load(Ordering::Acquire) {
        std::thread::sleep(POLL_INTERVAL);
    }
    drop(stream);
    shared.done.store(true, Ordering::Release);
    Ok(())
}

/// Convert interleaved input to mono and push into the preallocated ring buffer.
/// Allocation-free; extra samples are dropped when full/max reached.
fn push_input_samples(
    data: &[f32],
    channels: usize,
    producer: &mut Producer<f32>,
    shared: &Shared,
    max_frames: usize,
) {
    if shared.stop.load(Ordering::Relaxed) || shared.done.load(Ordering::Relaxed) {
        return;
    }
    let channels = channels.max(1);
    let mut local_peak = 0.0f32;
    let mut frames = shared.frames.load(Ordering::Relaxed);
    for frame in data.chunks(channels) {
        if frames >= max_frames {
            shared.done.store(true, Ordering::Release);
            shared.stop.store(true, Ordering::Release);
            break;
        }
        let mut sum = 0.0f32;
        for &s in frame {
            let s = if s.is_finite() { s } else { 0.0 };
            sum += s;
            let a = s.abs();
            if a > local_peak {
                local_peak = a;
            }
        }
        let mono = (sum / channels as f32).clamp(-1.0, 1.0);
        if producer.push(mono).is_err() {
            shared.done.store(true, Ordering::Release);
            shared.stop.store(true, Ordering::Release);
            break;
        }
        frames += 1;
    }
    shared.frames.store(frames, Ordering::Relaxed);
    // publish peak (relaxed; UI polls)
    let prev = f32::from_bits(shared.peak_bits.load(Ordering::Relaxed));
    let next = if local_peak > prev {
        local_peak
    } else {
        prev * 0.90 + local_peak * 0.10
    };
    shared.peak_bits.store(next.to_bits(), Ordering::Relaxed);
}

#[cfg(target_os = "macos")]
#[allow(unsafe_op_in_unsafe_fn)]
mod macos_tap {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;

    type OSStatus = i32;
    type UInt32 = u32;
    type AudioObjectID = u32;
    type AudioDeviceID = u32;
    type AudioDeviceIOProcID = *const c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioTimeStamp {
        _data: [u8; 88],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioBuffer {
        m_number_channels: UInt32,
        m_data_byte_size: UInt32,
        m_data: *mut c_void,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioBufferList {
        m_number_buffers: UInt32,
        m_buffers: [AudioBuffer; 1],
    }

    type AudioDeviceIOProc = unsafe extern "C" fn(
        in_device: AudioDeviceID,
        in_now: *const AudioTimeStamp,
        in_input_data: *const AudioBufferList,
        in_input_time: *const AudioTimeStamp,
        out_output_data: *mut AudioBufferList,
        in_output_time: *const AudioTimeStamp,
        in_client_data: *mut c_void,
    ) -> OSStatus;

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioHardwareCreateAggregateDevice(
            in_description: *const c_void,
            out_device_id: *mut AudioObjectID,
        ) -> OSStatus;
        fn AudioHardwareDestroyAggregateDevice(in_device_id: AudioObjectID) -> OSStatus;
        fn AudioDeviceCreateIOProcID(
            in_device: AudioDeviceID,
            in_proc: AudioDeviceIOProc,
            in_client_data: *mut c_void,
            out_proc_id: *mut AudioDeviceIOProcID,
        ) -> OSStatus;
        fn AudioDeviceDestroyIOProcID(
            in_device: AudioDeviceID,
            in_proc_id: AudioDeviceIOProcID,
        ) -> OSStatus;
        fn AudioDeviceStart(in_device: AudioDeviceID, in_proc_id: AudioDeviceIOProcID) -> OSStatus;
        fn AudioDeviceStop(in_device: AudioDeviceID, in_proc_id: AudioDeviceIOProcID) -> OSStatus;
        fn AudioObjectGetPropertyData(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: UInt32,
            in_qualifier_data: *const c_void,
            io_data_size: *mut UInt32,
            out_data: *mut c_void,
        ) -> OSStatus;
    }

    #[repr(C)]
    struct AudioObjectPropertyAddress {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct AudioStreamBasicDescription {
        sample_rate: f64,
        format_id: u32,
        format_flags: u32,
        bytes_per_packet: u32,
        frames_per_packet: u32,
        bytes_per_frame: u32,
        channels_per_frame: u32,
        bits_per_channel: u32,
        reserved: u32,
    }

    const fn fourcc(code: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*code)
    }
    const SYSTEM_OBJECT: AudioObjectID = 1;
    const SCOPE_GLOBAL: u32 = fourcc(b"glob");

    /// Reads a fixed-size Core Audio property.
    unsafe fn get_property<T>(object: AudioObjectID, selector: u32, out: &mut T) -> OSStatus {
        let address = AudioObjectPropertyAddress { selector, scope: SCOPE_GLOBAL, element: 0 };
        let mut size = std::mem::size_of::<T>() as UInt32;
        AudioObjectGetPropertyData(object, &address, 0, ptr::null(), &mut size, out as *mut T as *mut c_void)
    }

    /// UID (a retained CFString) of the default output device, which the
    /// aggregate device needs as its clock source.
    unsafe fn default_output_uid() -> Option<*const c_void> {
        let mut device: AudioDeviceID = 0;
        if get_property(SYSTEM_OBJECT, fourcc(b"dOut"), &mut device) != 0 || device == 0 {
            return None;
        }
        let mut uid: *const c_void = ptr::null();
        if get_property(device, fourcc(b"uid "), &mut uid) != 0 || uid.is_null() {
            return None;
        }
        Some(uid)
    }

    #[link(name = "objc", kind = "dylib")]
    unsafe extern "C" {
        fn objc_getClass(name: *const i8) -> *mut c_void;
        fn sel_registerName(name: *const i8) -> *mut c_void;
        fn objc_msgSend();
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
        fn CFNumberCreate(
            allocator: *const c_void,
            the_type: i32,
            value_ptr: *const c_void,
        ) -> *const c_void;
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const i8,
            encoding: u32,
        ) -> *const c_void;
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFArrayCreate(
            allocator: *const c_void,
            values: *const *const c_void,
            num_values: isize,
            callbacks: *const c_void,
        ) -> *const c_void;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFTypeArrayCallBacks: c_void;
        static kCFBooleanTrue: *const c_void;
        static kCFBooleanFalse: *const c_void;
    }

    const K_CFSTRING_ENCODING_UTF8: u32 = 0x0800_0100;

    unsafe fn msg_send_obj(obj: *mut c_void, sel: *mut c_void) -> *mut c_void {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        f(obj, sel)
    }
    unsafe fn msg_send_obj_obj(obj: *mut c_void, sel: *mut c_void, a: *mut c_void) -> *mut c_void {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        f(obj, sel, a)
    }

    unsafe fn cfstr(s: &str) -> *const c_void {
        let c = std::ffi::CString::new(s).unwrap_or_else(|_| std::ffi::CString::new("x").unwrap());
        CFStringCreateWithCString(ptr::null(), c.as_ptr(), K_CFSTRING_ENCODING_UTF8)
    }

    type CreateTapFn = unsafe extern "C" fn(*const c_void, *mut AudioObjectID) -> OSStatus;
    type DestroyTapFn = unsafe extern "C" fn(AudioObjectID) -> OSStatus;

    unsafe fn lookup_tap_symbols() -> Option<(CreateTapFn, DestroyTapFn)> {
        // CoreAudio exports these on macOS 14.2+.
        unsafe extern "C" {
            fn dlsym(handle: *mut c_void, symbol: *const i8) -> *mut c_void;
        }
        const RTLD_DEFAULT: isize = -2;
        let create_name = c"AudioHardwareCreateProcessTap".as_ptr();
        let destroy_name = c"AudioHardwareDestroyProcessTap".as_ptr();
        let create = dlsym(RTLD_DEFAULT as *mut c_void, create_name);
        let destroy = dlsym(RTLD_DEFAULT as *mut c_void, destroy_name);
        if create.is_null() || destroy.is_null() {
            return None;
        }
        Some((std::mem::transmute(create), std::mem::transmute(destroy)))
    }

    pub fn is_available() -> bool {
        unsafe { lookup_tap_symbols().is_some() }
    }

    struct TapContext {
        producer: Producer<f32>,
        shared: Arc<Shared>,
        max_frames: usize,
        channels: usize,
    }

    unsafe extern "C" fn io_proc(
        _in_device: AudioDeviceID,
        _in_now: *const AudioTimeStamp,
        in_input_data: *const AudioBufferList,
        _in_input_time: *const AudioTimeStamp,
        _out_output_data: *mut AudioBufferList,
        _in_output_time: *const AudioTimeStamp,
        in_client_data: *mut c_void,
    ) -> OSStatus {
        if in_client_data.is_null() || in_input_data.is_null() {
            return 0;
        }
        let ctx = &mut *(in_client_data as *mut TapContext);
        if ctx.shared.stop.load(Ordering::Relaxed) || ctx.shared.done.load(Ordering::Relaxed) {
            return 0;
        }
        let list = &*in_input_data;
        let buf_count = list.m_number_buffers as usize;
        // m_buffers is a variable-length array in reality; we handle at least first buffer.
        let buffers =
            std::slice::from_raw_parts(&list.m_buffers as *const AudioBuffer, buf_count.max(1));
        let mut local_peak = 0.0f32;
        let mut frames = ctx.shared.frames.load(Ordering::Relaxed);
        // Mix all buffers to mono.
        let frames_in_buf = buffers
            .iter()
            .map(|b| {
                let ch = (b.m_number_channels as usize).max(1);
                (b.m_data_byte_size as usize / std::mem::size_of::<f32>()) / ch
            })
            .min()
            .unwrap_or(0);
        for i in 0..frames_in_buf {
            if frames >= ctx.max_frames {
                ctx.shared.done.store(true, Ordering::Release);
                ctx.shared.stop.store(true, Ordering::Release);
                break;
            }
            let mut sum = 0.0f32;
            let mut count = 0usize;
            for b in buffers {
                let ch = (b.m_number_channels as usize).max(1);
                let samples = std::slice::from_raw_parts(
                    b.m_data as *const f32,
                    b.m_data_byte_size as usize / std::mem::size_of::<f32>(),
                );
                for c in 0..ch {
                    let s = samples.get(i * ch + c).copied().unwrap_or(0.0);
                    let s = if s.is_finite() { s } else { 0.0 };
                    sum += s;
                    count += 1;
                    let a = s.abs();
                    if a > local_peak {
                        local_peak = a;
                    }
                }
            }
            let mono = if count == 0 {
                0.0
            } else {
                (sum / count as f32).clamp(-1.0, 1.0)
            };
            if ctx.producer.push(mono).is_err() {
                ctx.shared.done.store(true, Ordering::Release);
                ctx.shared.stop.store(true, Ordering::Release);
                break;
            }
            frames += 1;
        }
        ctx.shared.frames.store(frames, Ordering::Relaxed);
        let prev = f32::from_bits(ctx.shared.peak_bits.load(Ordering::Relaxed));
        let next = if local_peak > prev {
            local_peak
        } else {
            prev * 0.90 + local_peak * 0.10
        };
        ctx.shared
            .peak_bits
            .store(next.to_bits(), Ordering::Relaxed);
        0
    }

    pub fn start_system_tap(max_seconds: usize) -> Result<CaptureHandle, String> {
        unsafe { start_system_tap_inner(max_seconds) }
    }

    unsafe fn start_system_tap_inner(max_seconds: usize) -> Result<CaptureHandle, String> {
        let (create_tap, destroy_tap) = lookup_tap_symbols().ok_or_else(|| {
            "System audio tap requires macOS 14.2 or newer. Select a loopback input device (e.g. BlackHole) instead.".to_string()
        })?;

        let cls = objc_getClass(c"CATapDescription".as_ptr());
        if cls.is_null() {
            return Err(
                "CATapDescription class not available. Use a loopback input device instead.".into(),
            );
        }
        let alloc_sel = sel_registerName(c"alloc".as_ptr());
        let init_sel = sel_registerName(c"initStereoGlobalTapButExcludeProcesses:".as_ptr());
        let obj = msg_send_obj(cls, alloc_sel);
        if obj.is_null() {
            return Err("Failed to allocate CATapDescription.".into());
        }
        // Pass empty NSArray for excluded processes.
        let nsarray_cls = objc_getClass(c"NSArray".as_ptr());
        let empty_array = if nsarray_cls.is_null() {
            ptr::null_mut()
        } else {
            msg_send_obj(nsarray_cls, sel_registerName(c"array".as_ptr()))
        };
        let tap_desc = msg_send_obj_obj(obj, init_sel, empty_array);
        if tap_desc.is_null() {
            return Err("Failed to create CATapDescription.".into());
        }
        // Set mute behavior to 0 (does not mute). Optional.
        let _ = sel_registerName(c"setMuteBehavior:".as_ptr());

        let mut tap_id: AudioObjectID = 0;
        let status = create_tap(tap_desc as *const c_void, &mut tap_id);
        if status != 0 {
            CFRelease(tap_desc as *const c_void);
            return Err(format!(
                "Could not create system audio tap (OSStatus {status}). Check System Settings > Privacy & Security > Screen & System Audio Recording, or select a loopback input device."
            ));
        }

        // Get tap UUID string via property? Easier: use the tap's UUID by reading kAudioTapPropertyUID.
        // For simplicity, build aggregate device using tap UID from the description.
        let uuid_sel = sel_registerName(c"UUID".as_ptr());
        let uuid_obj = msg_send_obj(tap_desc, uuid_sel);
        let uuid_str = if uuid_obj.is_null() {
            CFRelease(tap_desc as *const c_void);
            let _ = destroy_tap(tap_id);
            return Err("System audio tap has no UUID.".into());
        } else {
            let uuid_string_sel = sel_registerName(c"UUIDString".as_ptr());
            let nsstr = msg_send_obj(uuid_obj, uuid_string_sel);
            if nsstr.is_null() {
                CFRelease(tap_desc as *const c_void);
                let _ = destroy_tap(tap_id);
                return Err("Could not read tap UUID.".into());
            }
            nsstr
        };

        let tap_uid_cf = {
            let utf8_sel = sel_registerName(c"UTF8String".as_ptr());
            let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const i8 =
                std::mem::transmute(objc_msgSend as *const ());
            let cstr = f(uuid_str, utf8_sel);
            if cstr.is_null() {
                cfstr("")
            } else {
                CFStringCreateWithCString(ptr::null(), cstr, K_CFSTRING_ENCODING_UTF8)
            }
        };
        let Some(output_uid) = default_output_uid() else {
            CFRelease(tap_uid_cf);
            CFRelease(tap_desc as *const c_void);
            let _ = destroy_tap(tap_id);
            return Err("No default output device to capture from.".into());
        };

        // Keys from AudioHardware.h. macOS only feeds a tap through an
        // aggregate device that has a main (clock) sub-device, includes the
        // tap with drift compensation, and auto-starts the tap; without these
        // the IO proc is never called and nothing is recorded.
        let dict = |pairs: &[(*const c_void, *const c_void)]| {
            let keys: Vec<_> = pairs.iter().map(|p| p.0).collect();
            let values: Vec<_> = pairs.iter().map(|p| p.1).collect();
            CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                pairs.len() as isize,
                &kCFTypeDictionaryKeyCallBacks as *const _ as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const _ as *const c_void,
            )
        };
        let array = |items: &[*const c_void]| {
            CFArrayCreate(
                ptr::null(),
                items.as_ptr(),
                items.len() as isize,
                &kCFTypeArrayCallBacks as *const _ as *const c_void,
            )
        };
        let mut owned: Vec<*const c_void> = Vec::new();
        let mut cf = |v: *const c_void| {
            owned.push(v);
            v
        };
        let unique = format!("com.tonemorph.audio-copy.tap.{}", std::process::id());
        let sub_device = dict(&[(cf(cfstr("uid")), output_uid)]);
        let tap_entry = dict(&[
            (cf(cfstr("uid")), tap_uid_cf),
            (cf(cfstr("drift")), kCFBooleanTrue),
        ]);
        let sub_devices = array(&[sub_device]);
        let taps = array(&[tap_entry]);
        let agg_dict = dict(&[
            (cf(cfstr("name")), cf(cfstr("ToneMorph Audio Copy Tap"))),
            (cf(cfstr("uid")), cf(cfstr(&unique))),
            (cf(cfstr("master")), output_uid),
            (cf(cfstr("private")), kCFBooleanTrue),
            (cf(cfstr("stacked")), kCFBooleanFalse),
            (cf(cfstr("TapAutoStart")), kCFBooleanTrue),
            (cf(cfstr("subdevices")), sub_devices),
            (cf(cfstr("taps")), taps),
        ]);

        let mut agg_id: AudioObjectID = 0;
        let status = AudioHardwareCreateAggregateDevice(agg_dict, &mut agg_id);

        for v in [agg_dict, taps, sub_devices, tap_entry, sub_device, tap_uid_cf, output_uid] {
            CFRelease(v);
        }
        for v in owned {
            CFRelease(v);
        }
        CFRelease(tap_desc as *const c_void);

        if status != 0 {
            let _ = destroy_tap(tap_id);
            return Err(format!(
                "Could not create aggregate device for system tap (OSStatus {status}). Select a loopback input device instead."
            ));
        }

        // The tap delivers in its own format; use its real rate and channels.
        let mut format = AudioStreamBasicDescription::default();
        let fmt_status = get_property(tap_id, fourcc(b"tfmt"), &mut format);
        // Samples arrive at the aggregate device's clock (its main output
        // device), which can differ from the tap's nominal format, e.g.
        // Bluetooth headphones in hands-free mode run at 24 kHz.
        let mut device_rate: f64 = 0.0;
        let rate_status = get_property(agg_id, fourcc(b"nsrt"), &mut device_rate);
        let sample_rate: u32 = if rate_status == 0 && device_rate > 0.0 {
            device_rate.round() as u32
        } else if fmt_status == 0 && format.sample_rate > 0.0 {
            format.sample_rate.round() as u32
        } else {
            48_000
        };
        let channels: usize = if fmt_status == 0 && format.channels_per_frame > 0 {
            format.channels_per_frame as usize
        } else {
            2
        };
        let max_frames = max_seconds.saturating_mul(sample_rate as usize);
        let (producer, consumer) = RingBuffer::<f32>::new(max_frames.max(1));
        let shared = Shared::new(sample_rate);
        let thread_shared = shared.clone();

        let join = std::thread::Builder::new()
            .name("audio-copy-system-tap".into())
            .spawn(move || unsafe {
                let mut ctx = Box::new(TapContext {
                    producer,
                    shared: thread_shared.clone(),
                    max_frames,
                    channels,
                });
                let ctx_ptr = (&mut *ctx) as *mut TapContext as *mut c_void;
                let mut proc_id: AudioDeviceIOProcID = ptr::null();
                let st = AudioDeviceCreateIOProcID(agg_id, io_proc, ctx_ptr, &mut proc_id);
                if st != 0 {
                    thread_shared.set_error(format!(
                        "Could not create IO proc for system tap (OSStatus {st}). Check audio capture permissions."
                    ));
                    let _ = AudioHardwareDestroyAggregateDevice(agg_id);
                    let _ = destroy_tap(tap_id);
                    return;
                }
                let st = AudioDeviceStart(agg_id, proc_id);
                if st != 0 {
                    thread_shared.set_error(format!(
                        "Could not start system audio tap (OSStatus {st}). Check System Settings > Privacy & Security > Screen & System Audio Recording."
                    ));
                    let _ = AudioDeviceDestroyIOProcID(agg_id, proc_id);
                    let _ = AudioHardwareDestroyAggregateDevice(agg_id);
                    let _ = destroy_tap(tap_id);
                    return;
                }
                while !thread_shared.stop.load(Ordering::Acquire)
                    && !thread_shared.done.load(Ordering::Acquire)
                {
                    std::thread::sleep(POLL_INTERVAL);
                }
                let _ = AudioDeviceStop(agg_id, proc_id);
                let _ = AudioDeviceDestroyIOProcID(agg_id, proc_id);
                let _ = AudioHardwareDestroyAggregateDevice(agg_id);
                let _ = destroy_tap(tap_id);
                thread_shared.done.store(true, Ordering::Release);
                drop(ctx);
            })
            .map_err(|e| format!("Could not start system tap thread: {e}"))?;

        Ok(CaptureHandle {
            shared,
            consumer: Some(consumer),
            max_frames,
            source_label: "System Audio (macOS Process Tap)".into(),
            join: Some(join),
        })
    }
}

/// Downmix interleaved samples to mono. Public for tests.
pub fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    let channels = channels.max(1);
    interleaved
        .chunks(channels)
        .map(|frame| {
            let sum: f32 = frame.iter().copied().filter(|s| s.is_finite()).sum();
            (sum / channels as f32).clamp(-1.0, 1.0)
        })
        .collect()
}

/// Linear resample from `src_rate` to `dst_rate`. Public for tests.
pub fn resample_linear(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    let src_rate = src_rate.max(1);
    let dst_rate = dst_rate.max(1);
    if input.is_empty() || src_rate == dst_rate {
        return input.to_vec();
    }
    let out_len = ((input.len() as u64 * dst_rate as u64) / src_rate as u64) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = (i as f64 * src_rate as f64) / dst_rate as f64;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        let a = input.get(idx).copied().unwrap_or(0.0);
        let b = input.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

/// Drain all available mono samples from a consumer into a Clip.
pub fn drain_to_clip(
    consumer: &mut rtrb::Consumer<f32>,
    sample_rate: u32,
    name: impl Into<String>,
) -> Result<Clip, String> {
    let available = consumer.slots();
    let mut samples = Vec::with_capacity(available);
    while let Ok(sample) = consumer.pop() {
        samples.push(sample);
    }
    if samples.is_empty() {
        return Err("No audio was captured. Check the selected source and permissions.".into());
    }
    let sample_rate = sample_rate.max(1);
    let duration_secs = samples.len() as f32 / sample_rate as f32;
    Ok(Clip {
        side: None,
        samples: Arc::new(samples),
        sample_rate,
        name: name.into(),
        duration_secs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_stereo_to_mono_averages_channels() {
        let mono = downmix_to_mono(&[1.0, -1.0, 0.5, 0.0], 2);
        assert_eq!(mono, vec![0.0, 0.25]);
    }

    #[test]
    fn downmix_clamps_and_ignores_non_finite() {
        let mono = downmix_to_mono(&[f32::NAN, 1.0, 2.0, 2.0], 2);
        assert_eq!(mono.len(), 2);
        assert_eq!(mono[0], 0.5);
        assert_eq!(mono[1], 1.0);
    }

    #[test]
    fn push_input_samples_writes_mono_and_respects_max_frames() {
        let (mut producer, mut consumer) = RingBuffer::<f32>::new(8);
        let shared = Shared::new(48_000);
        let data = [1.0f32, -1.0, 0.2, 0.4, 0.6, 0.8]; // 3 stereo frames
        push_input_samples(&data, 2, &mut producer, shared.as_ref(), 2);
        let mut out = Vec::new();
        while let Ok(s) = consumer.pop() {
            out.push(s);
        }
        assert_eq!(out.len(), 2);
        assert!((out[0] - 0.0).abs() < 1e-6);
        assert!((out[1] - 0.3).abs() < 1e-6);
        assert_eq!(shared.frames.load(Ordering::Relaxed), 2);
        assert!(shared.done.load(Ordering::Relaxed));
    }

    #[test]
    fn drain_to_clip_builds_clip_with_correct_metadata() {
        let (mut producer, mut consumer) = RingBuffer::<f32>::new(16);
        for s in [0.1, -0.2, 0.3, -0.4] {
            producer.push(s).unwrap();
        }
        let clip = drain_to_clip(&mut consumer, 8000, "rec.wav").unwrap();
        assert_eq!(clip.name, "rec.wav");
        assert_eq!(clip.sample_rate, 8000);
        assert_eq!(&*clip.samples, &[0.1, -0.2, 0.3, -0.4]);
        assert!((clip.duration_secs - 0.0005).abs() < 1e-6);
    }

    #[test]
    fn drain_to_clip_rejects_empty_buffer() {
        let (_producer, mut consumer) = RingBuffer::<f32>::new(8);
        let result = drain_to_clip(&mut consumer, 44100, "x");
        assert!(result.is_err());
        let err = match result {
            Ok(_) => panic!("expected error"),
            Err(e) => e,
        };
        assert!(err.contains("No audio was captured"));
    }

    #[test]
    fn resample_linear_preserves_length_ratio() {
        let input: Vec<f32> = (0..100).map(|i| i as f32 / 100.0).collect();
        let out = resample_linear(&input, 48_000, 16_000);
        assert_eq!(out.len(), 33); // 100 * 16000 / 48000
        assert!((out[0] - 0.0).abs() < 1e-6);
        // last sample should be near end of input
        assert!(*out.last().unwrap() > 0.3);
    }

    #[test]
    fn resample_linear_same_rate_returns_copy() {
        let input = vec![0.1, 0.2, 0.3];
        let out = resample_linear(&input, 44100, 44100);
        assert_eq!(out, input);
    }

    #[test]
    fn default_source_is_non_panicking() {
        let _ = default_source();
        let _ = list_sources();
    }
}

/// Manual probe: `cargo test --lib system_tap_probe -- --ignored --nocapture`
/// while something is playing. Prints what the macOS system tap captured.
#[cfg(all(test, target_os = "macos"))]
mod probe {
    use super::*;

    #[test]
    #[ignore]
    fn system_tap_probe() {
        let handle = start_capture(CaptureConfig {
            source: CaptureSourceId::SystemTap,
            max_seconds: 5,
        });
        let handle = match handle {
            Ok(h) => h,
            Err(e) => panic!("start failed: {e}"),
        };
        for _ in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let s = handle.snapshot();
            eprintln!("frames={} peak={:.4} err={:?}", s.frames_captured, s.peak, s.error);
        }
        match handle.stop_and_take_clip("probe") {
            Ok(clip) => {
                let peak = clip.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                eprintln!("clip: {} samples @ {} Hz, peak {peak:.4}", clip.samples.len(), clip.sample_rate);
            }
            Err(e) => eprintln!("clip error: {e}"),
        }
    }
}
