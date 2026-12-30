//! Values of the main thread inside of something that could go to another one.

use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::thread::ThreadId;

/// WinUI wants handlers and objects that any thread could use, and uses those of a window only on
/// the thread of the window. This holds what belongs to that thread, such as signals, and refuses
/// all others.
pub struct Here<T> {
    value: ManuallyDrop<T>,
    home: ThreadId,
}

// SAFETY: `deref` and `drop` touch the value only on the thread that has made it.
unsafe impl<T> Send for Here<T> {}
// SAFETY: the same.
unsafe impl<T> Sync for Here<T> {}

impl<T> Here<T> {
    pub fn new(value: T) -> Here<T> {
        Here { value: ManuallyDrop::new(value), home: std::thread::current().id() }
    }

    fn is_home(&self) -> bool {
        std::thread::current().id() == self.home
    }
}

impl<T> Deref for Here<T> {
    type Target = T;

    fn deref(&self) -> &T {
        assert!(self.is_home(), "something of the window is used on another thread");
        &self.value
    }
}

impl<T> Drop for Here<T> {
    fn drop(&mut self) {
        // On another thread it stays in memory, which is better than what could happen.
        if self.is_home() {
            // SAFETY: nobody uses the value after this.
            unsafe { ManuallyDrop::drop(&mut self.value) }
        }
    }
}
