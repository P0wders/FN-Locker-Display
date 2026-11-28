//! Decodes images on background threads.
//!
//! egui_extras' built-in image loader decodes PNGs on the UI thread. When many
//! new tiles appear at once (closing the details panel adds two columns,
//! fast scrolling, switching category), that's dozens of decodes in a single
//! frame and the window freezes for a moment, so animations jump instead of
//! playing. This loader hands the decoding to a few worker threads and
//! reports "pending" until the pixels are ready, like a download.

use eframe::egui::{
    self,
    load::{Bytes, BytesPoll, ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint},
    ColorImage,
};
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

enum Slot {
    Pending,
    Done(Result<Arc<ColorImage>, String>),
}

type Cache = Arc<Mutex<HashMap<String, Slot>>>;

struct Job {
    uri: String,
    bytes: Bytes,
    ctx: egui::Context,
}

pub struct AsyncImageLoader {
    cache: Cache,
    jobs: Mutex<mpsc::Sender<Job>>,
}

impl AsyncImageLoader {
    pub const ID: &'static str = egui::generate_loader_id!(AsyncImageLoader);

    pub fn new() -> Self {
        let cache: Cache = Arc::default();
        let (tx, rx) = mpsc::channel::<Job>();
        let rx = Arc::new(Mutex::new(rx));
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1)).clamp(1, 4);
        for k in 0..workers {
            let (rx, cache) = (rx.clone(), cache.clone());
            let _ = std::thread::Builder::new().name(format!("image-decode-{k}")).spawn(move || loop {
                let job = match rx.lock().unwrap().recv() {
                    Ok(job) => job,
                    Err(_) => break, // loader dropped
                };
                // Skip images that were released (scrolled away) while queued.
                if !matches!(cache.lock().unwrap().get(&job.uri), Some(Slot::Pending)) {
                    continue;
                }
                let result = decode(&job.bytes);
                if let Some(slot) = cache.lock().unwrap().get_mut(&job.uri) {
                    if matches!(slot, Slot::Pending) {
                        *slot = Slot::Done(result);
                    }
                }
                job.ctx.request_repaint();
            });
        }
        Self { cache, jobs: Mutex::new(tx) }
    }
}

fn decode(bytes: &[u8]) -> Result<Arc<ColorImage>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Ok(Arc::new(ColorImage::from_rgba_unmultiplied(size, img.as_raw())))
}

impl ImageLoader for AsyncImageLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &egui::Context, uri: &str, _: SizeHint) -> ImageLoadResult {
        if uri.ends_with(".svg") {
            return Err(LoadError::NotSupported);
        }
        if let Some(slot) = self.cache.lock().unwrap().get(uri) {
            return match slot {
                Slot::Pending => Ok(ImagePoll::Pending { size: None }),
                Slot::Done(Ok(image)) => Ok(ImagePoll::Ready { image: image.clone() }),
                Slot::Done(Err(e)) => Err(LoadError::Loading(e.clone())),
            };
        }
        match ctx.try_load_bytes(uri) {
            Ok(BytesPoll::Ready { bytes, mime, .. }) => {
                if mime.as_deref().is_some_and(|m| m.contains("svg")) || image::guess_format(&bytes).is_err() {
                    return Err(LoadError::NotSupported);
                }
                self.cache.lock().unwrap().insert(uri.to_owned(), Slot::Pending);
                let job = Job { uri: uri.to_owned(), bytes, ctx: ctx.clone() };
                if self.jobs.lock().unwrap().send(job).is_err() {
                    self.cache.lock().unwrap().remove(uri);
                    return Err(LoadError::Loading("image decoder stopped".into()));
                }
                Ok(ImagePoll::Pending { size: None })
            }
            Ok(BytesPoll::Pending { size }) => Ok(ImagePoll::Pending { size }),
            Err(e) => Err(e),
        }
    }

    fn forget(&self, uri: &str) {
        self.cache.lock().unwrap().remove(uri);
    }

    fn forget_all(&self) {
        self.cache.lock().unwrap().clear();
    }

    fn byte_size(&self) -> usize {
        self.cache
            .lock()
            .unwrap()
            .values()
            .map(|s| match s {
                Slot::Done(Ok(img)) => img.pixels.len() * 4,
                _ => 0,
            })
            .sum()
    }
}
