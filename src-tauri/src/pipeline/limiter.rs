//! Global container cap: a `tokio::sync::Semaphore` whose size follows
//! `GlobalSettings::max_concurrent_containers` (resizable at runtime).

use std::sync::{Arc, Mutex};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub struct ContainerLimiter {
    semaphore: Arc<Semaphore>,
    capacity: Mutex<u32>,
}

impl ContainerLimiter {
    pub fn new(capacity: u32) -> Self {
        let capacity = capacity.max(1);
        Self {
            semaphore: Arc::new(Semaphore::new(capacity as usize)),
            capacity: Mutex::new(capacity),
        }
    }

    /// Wait for a container slot.
    pub async fn acquire(&self) -> OwnedSemaphorePermit {
        self.semaphore
            .clone()
            .acquire_owned()
            .await
            .expect("container semaphore is never closed")
    }

    /// Grow immediately; shrink as running containers release their slots.
    pub fn set_capacity(&self, capacity: u32) {
        let capacity = capacity.max(1);
        let mut current = self.capacity.lock().unwrap_or_else(|e| e.into_inner());
        if capacity > *current {
            self.semaphore.add_permits((capacity - *current) as usize);
        } else if capacity < *current {
            let shrink = *current - capacity;
            let semaphore = self.semaphore.clone();
            tokio::spawn(async move {
                if let Ok(permits) = semaphore.acquire_many_owned(shrink).await {
                    permits.forget();
                }
            });
        }
        *current = capacity;
    }

    pub fn capacity(&self) -> u32 {
        *self.capacity.lock().unwrap_or_else(|e| e.into_inner())
    }
}
