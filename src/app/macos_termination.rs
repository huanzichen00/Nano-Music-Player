//! AppKit and the Slint event loop share the main thread.
use std::cell::RefCell;

thread_local! {
    static ON_QUIT: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

unsafe extern "C" {
    fn nano_watch_termination(callback: Option<extern "C" fn()>);
}

extern "C" fn terminate() {
    let callback = ON_QUIT.take();
    if let Some(callback) = callback {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(callback));
    }
}

pub(super) struct Observer;

impl Observer {
    pub(super) fn install(callback: impl FnOnce() + 'static) -> Self {
        ON_QUIT.set(Some(Box::new(callback)));
        // SAFETY: Called on the AppKit main thread. The native observer has
        // no Rust context pointer and is removed when the event loop returns.
        unsafe { nano_watch_termination(Some(terminate)) };
        Self
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        unsafe { nano_watch_termination(None) };
        ON_QUIT.take();
    }
}
