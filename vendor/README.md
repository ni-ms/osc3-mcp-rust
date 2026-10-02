# Shared local baseview patch

`baseview` is copied from vizia/baseview at
`bd7774294ebd6a4ea497e9c02655a4abd0408137`, including its MIT and Apache-2.0
licenses. Both git sources in the root Cargo.toml resolve to this single local
package: NIH-plug's standalone host and the Vizia editor share its compiled code.

The Vizia fork retains deferred macOS focus events and uses keyboard-types 0.7.
The standalone host ignores keyboard events and uses the same window API, so it
does not require the older RustAudio fork or keyboard-types 0.6.

The local macOS patch guards against a nil NSWindow in
`become_first_responder` and `handle_notification`. AppKit calls
`becomeFirstResponder` during `viewWillMoveToWindow`, before `[view window]` is
set. Sending `isKeyWindow` to that nil pointer through objc 0.2.7 constructs a
null Rust reference and aborts on current debug builds. Returning YES accepts
the responder without emitting a focus event until a window is attached.
Detached views also ignore window notifications.

The manifest declares objc's legacy `cargo-clippy` cfg to avoid macro warnings.
Other upstream source code is unchanged. These fixes live in the repository,
without modifying the user's Cargo cache.
