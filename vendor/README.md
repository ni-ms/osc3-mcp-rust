# Shared local baseview patch

`baseview` is copied from vizia/baseview at
`77fec022db136fb771d5775ae13d088f4f166c04`, including its MIT and Apache-2.0
licenses. The upstream demo applications and their development dependencies are omitted. The Vizia editor uses this copy on all supported platforms.

The local macOS patch guards against a nil NSWindow in
`become_first_responder` and `handle_notification`. AppKit calls
`becomeFirstResponder` during `viewWillMoveToWindow`, before `[view window]` is
set. Sending `isKeyWindow` to that nil pointer through objc 0.2.7 constructs a
null Rust reference and aborts on current debug builds. Returning YES accepts
the responder without emitting a focus event until a window is attached.
Detached views also ignore window notifications.

The manifest declares objc's legacy `cargo-clippy` cfg to avoid macro warnings.
The window handle exposes native show/hide operations so hosts can hide the editor without destroying its state.

## Vizia adapter

`vizia_plug` is adapted from vizia/vizia-plug revision
`6ade756b2e5997bbb103d7c377d4746d84876719` under its included MIT license.
It connects the existing Vizia lens-based UI to Nice-plug 0.4's embedded and
standalone editor lifecycle and forwards parameter gestures to the host.
