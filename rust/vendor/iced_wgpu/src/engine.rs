use crate::graphics::{Antialiasing, Shell};
use crate::primitive;
use crate::quad;
use crate::text;
use crate::triangle;

use std::sync::{Arc, RwLock};
#[cfg(any(feature = "image", feature = "svg"))]
use std::sync::{Mutex, PoisonError};

#[derive(Clone)]
pub struct Engine {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) format: wgpu::TextureFormat,

    pub(crate) quad_pipeline: quad::Pipeline,
    pub(crate) text_pipeline: text::Pipeline,
    pub(crate) triangle_pipeline: triangle::Pipeline,
    #[cfg(any(feature = "image", feature = "svg"))]
    pub(crate) image_pipeline: crate::image::Pipeline,
    pub(crate) primitive_storage: Arc<RwLock<primitive::Storage>>,
    /// drg: the pictures of the last window that closed, for the next one that opens.
    #[cfg(any(feature = "image", feature = "svg"))]
    spare: Arc<Mutex<Option<crate::image::Cache>>>,
    _shell: Shell,
}

impl Engine {
    pub fn new(
        _adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        antialiasing: Option<Antialiasing>, // TODO: Initialize AA pipelines lazily
        shell: Shell,
    ) -> Self {
        Self {
            format,

            quad_pipeline: quad::Pipeline::new(&device, format),
            text_pipeline: text::Pipeline::new(&device, &queue, format),
            triangle_pipeline: triangle::Pipeline::new(
                &device,
                format,
                antialiasing,
            ),

            #[cfg(any(feature = "image", feature = "svg"))]
            image_pipeline: {
                let backend = _adapter.get_info().backend;

                crate::image::Pipeline::new(&device, format, backend)
            },

            primitive_storage: Arc::new(RwLock::new(
                primitive::Storage::default(),
            )),

            #[cfg(any(feature = "image", feature = "svg"))]
            spare: Arc::new(Mutex::new(None)),

            device,
            queue,
            _shell: shell,
        }
    }

    #[cfg(any(feature = "image", feature = "svg"))]
    pub fn create_image_cache(&self) -> crate::image::Cache {
        let spare =
            self.spare.lock().unwrap_or_else(PoisonError::into_inner).take();

        spare.unwrap_or_else(|| {
            self.image_pipeline.create_cache(
                &self.device,
                &self.queue,
                &self._shell,
            )
        })
    }

    /// drg: only one waits, the one with the most in it.
    #[cfg(any(feature = "image", feature = "svg"))]
    pub fn give_back(&self, mut cache: crate::image::Cache) {
        cache.rest();

        let mut spare =
            self.spare.lock().unwrap_or_else(PoisonError::into_inner);

        let other = match spare.take() {
            Some(old) if old.worth() > cache.worth() => {
                *spare = Some(old);
                Some(cache)
            }
            old => {
                *spare = Some(cache);
                old
            }
        };

        // Dropping one waits for its thread.
        drop(spare);
        drop(other);
    }

    pub fn trim(&mut self) {
        self.text_pipeline.trim();

        self.primitive_storage
            .write()
            .expect("primitive storage should be writable")
            .trim();
    }
}
