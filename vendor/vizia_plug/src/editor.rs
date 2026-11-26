use crate::{widgets::ParamModel, ViziaState, ViziaTheming};
use crossbeam::atomic::AtomicCell;
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::{
    dpi::{LogicalSize, NativeSize},
    Editor, EditorHandle, HostMethods, ParentWindowHandle, ResizeHint, SpawnedEditor,
};
use raw_window_handle::{HasRawWindowHandle, RawWindowHandle};
use std::{
    cell::{Cell, RefCell},
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use vizia::prelude::*;

#[derive(Clone)]
pub struct ViziaEditor {
    pub(crate) vizia_state: Arc<ViziaState>,
    pub(crate) app: Arc<dyn Fn(&mut Context, GuiContext) + Send + Sync>,
    pub(crate) theming: ViziaTheming,
    pub(crate) scale: Arc<AtomicCell<f64>>,
}

pub struct Handle {
    changed: Arc<AtomicBool>,
}

// Nice-plug keeps this window on the GUI thread. Only Handle crosses threads.
pub struct EditorWindow {
    editor: ViziaEditor,
    context: GuiContext,
    parent: Cell<Option<ParentWindowHandle>>,
    child: RefCell<Option<WindowHandle>>,
    changed: Arc<AtomicBool>,
}

struct Parent(ParentWindowHandle);
// The host owns this handle for the lifetime of its embedded child.
unsafe impl HasRawWindowHandle for Parent {
    fn raw_window_handle(&self) -> RawWindowHandle {
        use raw_window_handle::*;
        match self.0 {
            ParentWindowHandle::AppKitNsView(view) => {
                let mut h = AppKitWindowHandle::empty();
                h.ns_view = view.as_ptr();
                RawWindowHandle::AppKit(h)
            }
            ParentWindowHandle::Win32Hwnd(hwnd) => {
                let mut h = Win32WindowHandle::empty();
                h.hwnd = hwnd.get() as *mut _;
                RawWindowHandle::Win32(h)
            }
            ParentWindowHandle::XlibWindow(id) => {
                let mut h = XlibWindowHandle::empty();
                h.window = id;
                RawWindowHandle::Xlib(h)
            }
            ParentWindowHandle::XcbWindow(id) => {
                let mut h = XcbWindowHandle::empty();
                h.window = id.get();
                RawWindowHandle::Xcb(h)
            }
        }
    }
}

impl EditorWindow {
    fn application(&self) -> Application<impl Fn(&mut Context) + Send + 'static> {
        let app = self.editor.app.clone();
        let context = self.context.clone();
        let changed = self.changed.clone();
        let mut application = Application::new(move |cx| {
            cx.set_default_font(&["Noto Sans"]);
            cx.add_stylesheet(include_style!("src/assets/theme.css"))
                .expect("built-in editor theme");
            cx.add_stylesheet(include_style!("src/assets/widgets.css"))
                .expect("built-in widget theme");
            ParamModel {
                context: context.clone(),
            }
            .build(cx);
            app(cx, context.clone());
        })
        .inner_size(self.editor.vizia_state.inner_logical_size())
        .user_scale_factor(self.editor.vizia_state.user_scale_factor())
        .on_idle(move |cx| {
            if changed.swap(false, Ordering::Relaxed) {
                cx.emit_custom(
                    Event::new(crate::widgets::RawParamEvent::ParametersChanged)
                        .propagate(Propagation::Subtree),
                );
            }
        });
        if !cfg!(target_os = "macos") {
            application = application
                .with_scale_policy(WindowScalePolicy::ScaleFactor(self.editor.scale.load()));
        }
        if self.editor.theming == ViziaTheming::None {
            application = application.ignore_default_theme();
        }
        application
    }
    fn close(&self) {
        if let Some(mut child) = self.child.borrow_mut().take() {
            child.close();
        }
        self.editor.vizia_state.open.store(false, Ordering::Release);
    }
}

impl Drop for EditorWindow {
    fn drop(&mut self) {
        self.close();
    }
}

impl Editor for ViziaEditor {
    type Handle = Handle;
    fn spawn(
        &self,
        parent: Option<ParentWindowHandle>,
        _wait_for_parent: bool,
        scale: Option<f64>,
        context: GuiContext,
        _host: Option<HostMethods>,
    ) -> Result<SpawnedEditor<Handle>, Box<dyn std::error::Error>> {
        self.scale.store(scale.unwrap_or(1.0));
        let changed = Arc::new(AtomicBool::new(false));
        Ok(SpawnedEditor {
            handle: Handle {
                changed: changed.clone(),
            },
            window: EditorWindow {
                editor: self.clone(),
                context,
                parent: Cell::new(parent),
                child: RefCell::new(None),
                changed,
            },
        })
    }
    fn size(&self) -> NativeSize<u32> {
        let (width, height) = self.vizia_state.scaled_logical_size();
        NativeSize::from_size(LogicalSize::new(width, height).into(), self.scale.load())
    }
    fn resize_hint(&self) -> ResizeHint {
        ResizeHint::non_resizable()
    }
}

impl EditorHandle for Handle {
    type Window = EditorWindow;
    type Error = io::Error;
    fn run_until_closed(window: EditorWindow) -> io::Result<()> {
        window
            .editor
            .vizia_state
            .open
            .store(true, Ordering::Release);
        window
            .application()
            .run()
            .map_err(|e| io::Error::other(format!("{e:?}")))
    }
    fn set_parent(&self, parent: ParentWindowHandle, window: &EditorWindow) -> io::Result<()> {
        window.close();
        window.parent.set(Some(parent));
        Ok(())
    }
    fn show(&self, window: &EditorWindow) -> io::Result<()> {
        if let Some(child) = window.child.borrow().as_ref() {
            child.set_visible(true);
            return Ok(());
        }
        {
            let parent = window
                .parent
                .get()
                .ok_or_else(|| io::Error::other("missing host window"))?;
            let child = window.application().open_parented(&Parent(parent));
            window.child.replace(Some(child));
            window
                .editor
                .vizia_state
                .open
                .store(true, Ordering::Release);
        }
        Ok(())
    }
    fn hide(&self, window: &EditorWindow) -> io::Result<()> {
        if let Some(child) = window.child.borrow().as_ref() {
            child.set_visible(false);
        }
        Ok(())
    }
    fn set_size(&self, size: NativeSize<u32>, window: &EditorWindow) -> io::Result<()> {
        if size == window.editor.size() {
            Ok(())
        } else {
            Err(io::Error::other("fixed-size editor"))
        }
    }
    fn set_fallback_scale_factor(&self, scale: f64, window: &EditorWindow) -> io::Result<()> {
        if window.child.borrow().is_some() && window.editor.scale.load() != scale {
            return Err(io::Error::other("cannot rescale an open editor"));
        }
        window.editor.scale.store(scale);
        Ok(())
    }
    fn host_main_thread_callback(&self, _: &EditorWindow) {}
    fn state_changed(&self) {
        self.changed.store(true, Ordering::Relaxed);
    }
    fn param_value_changed(&self, _: &str, _: f32) {
        self.state_changed();
    }
    fn param_modulation_changed(&self, _: &str, _: f32) {
        self.state_changed();
    }
}
