//! Let a sign-in clean up before Ctrl+C or a closed terminal ends Halte.
//!
//! The terminal also signals the provider, so its exit ends the wait.
use signal_hook::consts::{SIGHUP, SIGINT};
use signal_hook::flag;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Clone)]
struct Flags {
    terminate: Arc<AtomicBool>,
    received: Arc<AtomicBool>,
}

// Handlers cannot be removed without losing the default action, so install them once.
static FLAGS: Mutex<Option<Flags>> = Mutex::new(None);

/// Postpones termination until dropped.
pub(crate) struct Hold(Flags);

/// Start postponing termination.
///
/// # Errors
/// The signal handlers could not be installed.
pub(crate) fn hold() -> io::Result<Hold> {
    let mut installed = FLAGS.lock().unwrap_or_else(PoisonError::into_inner);
    let flags = match &*installed {
        Some(flags) => flags.clone(),
        None => {
            let flags = Flags {
                terminate: Arc::new(AtomicBool::new(true)),
                received: Arc::new(AtomicBool::new(false)),
            };
            for signal in [SIGINT, SIGHUP] {
                flag::register_conditional_default(signal, Arc::clone(&flags.terminate))?;
                flag::register(signal, Arc::clone(&flags.received))?;
            }
            installed.insert(flags).clone()
        }
    };
    flags.received.store(false, Ordering::SeqCst);
    flags.terminate.store(false, Ordering::SeqCst);
    Ok(Hold(flags))
}

impl Hold {
    pub(crate) fn received(&self) -> bool {
        self.0.received.load(Ordering::SeqCst)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.terminate.store(true, Ordering::SeqCst);
    }
}
