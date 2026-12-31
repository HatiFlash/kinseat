//! Images des jeux et des applications : l'icône rangée dans leur `.exe`, ou la jaquette que
//! Steam garde déjà sur ce PC. Aucun téléchargement, aucune clé.
use egui::{Color32, ColorImage, TextureHandle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Exe(PathBuf),
    /// Exécutable inconnu : on prend le plus gros du dossier.
    Folder(PathBuf),
    Steam(String, PathBuf),
}

pub struct Art {
    pub texture: TextureHandle,
    /// Couleur dominante, pour la carte derrière l'icône.
    pub color: Color32,
    /// Vraie jaquette, à afficher bord à bord.
    pub cover: bool,
}

type Wanted = (String, Origin);
type Loaded = (String, Option<(ColorImage, bool)>);

#[derive(Default)]
pub struct Shelf {
    arts: HashMap<String, Option<Art>>,
    worker: Option<(Sender<Wanted>, Receiver<Loaded>)>,
}

impl Shelf {
    /// Image de `key` ; la première demande la charge en arrière-plan.
    pub fn art(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        origin: impl FnOnce() -> Origin,
    ) -> Option<&Art> {
        if !self.arts.contains_key(key) {
            self.arts.insert(key.to_owned(), None);
            let worker = self.worker.get_or_insert_with(|| start(ctx.clone()));
            let _ = worker.0.send((key.to_owned(), origin()));
        }
        self.arts.get(key).and_then(Option::as_ref)
    }

    /// À appeler une fois par image : range ce que le fil a chargé.
    pub fn receive(&mut self, ctx: &egui::Context) {
        let Some((_, loaded)) = &self.worker else {
            return;
        };
        for (key, image) in loaded.try_iter() {
            let art = image.map(|(image, cover)| Art {
                color: dominant(&image),
                texture: ctx.load_texture(
                    format!("icone-{key}"),
                    image,
                    egui::TextureOptions::LINEAR
                        .with_mipmap_mode(Some(egui::TextureFilter::Linear)),
                ),
                cover,
            });
            self.arts.insert(key, art);
        }
    }
}

fn start(ctx: egui::Context) -> (Sender<(String, Origin)>, Receiver<Loaded>) {
    let (ask, asked) = std::sync::mpsc::channel::<(String, Origin)>();
    let (done, loaded) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok((key, origin)) = asked.recv() {
            if done.send((key, load(&origin))).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    (ask, loaded)
}

fn load(origin: &Origin) -> Option<(ColorImage, bool)> {
    match origin {
        Origin::Exe(path) => exe_icon(path).map(|image| (image, false)),
        Origin::Folder(folder) => {
            biggest_exe(folder).and_then(|exe| exe_icon(&exe).map(|image| (image, false)))
        }
        Origin::Steam(id, folder) => steam_cover(id)
            .map(|image| (image, true))
            .or_else(|| load(&Origin::Folder(folder.clone()))),
    }
}

fn biggest_exe(folder: &Path) -> Option<PathBuf> {
    fn collect(folder: &Path, depth: usize, best: &mut Option<(u64, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if depth > 0 {
                    collect(&path, depth - 1, best);
                }
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && best.as_ref().is_none_or(|(size, _)| meta.len() > *size)
            {
                *best = Some((meta.len(), path));
            }
        }
    }
    let mut best = None;
    collect(folder, 2, &mut best);
    best.map(|(_, path)| path)
}

/// Jaquette du cache local de Steam, ramenée à une taille raisonnable.
fn steam_cover(id: &str) -> Option<ColorImage> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let folder = steam_folder()?
        .join("appcache")
        .join("librarycache")
        .join(id);
    // Selon l'âge du cache, l'image est à la racine ou dans un sous-dossier.
    let mut folders = vec![folder.clone()];
    folders.extend(
        std::fs::read_dir(&folder)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir()),
    );
    let file = [
        "library_600x900.jpg",
        "library_capsule.jpg",
        "header.jpg",
        "library_header.jpg",
    ]
    .iter()
    .flat_map(|name| folders.iter().map(move |folder| folder.join(name)))
    .find(|path| path.is_file())?;
    let image = image::open(file).ok()?;
    let image = image.thumbnail(300, 450).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    ))
}

#[cfg(windows)]
fn steam_folder() -> Option<PathBuf> {
    crate::apps::registry_text(r"SOFTWARE\WOW6432Node\Valve\Steam", Some("InstallPath"))
        .map(PathBuf::from)
}

#[cfg(not(windows))]
fn steam_folder() -> Option<PathBuf> {
    None
}

/// Couleur la plus présente parmi les pixels colorés de l'icône ; gris bleuté sinon.
fn dominant(image: &ColorImage) -> Color32 {
    let mut sum = [0.0_f32; 3];
    let mut total = 0.0;
    for pixel in &image.pixels {
        let [r, g, b, a] = pixel.to_srgba_unmultiplied().map(f32::from);
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let weight = a / 255.0 * ((high - low) / 255.0).powi(2);
        for (channel, value) in sum.iter_mut().zip([r, g, b]) {
            *channel += value * weight;
        }
        total += weight;
    }
    if total < image.pixels.len() as f32 * 0.002 {
        return Color32::from_rgb(0x7c, 0x88, 0x9e);
    }
    let [r, g, b] = sum.map(|channel| (channel / total).round() as u8);
    Color32::from_rgb(r, g, b)
}

/// Icône de 128 px d'un exécutable.
#[cfg(windows)]
fn exe_icon(path: &Path) -> Option<ColorImage> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, HBITMAP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, GetIconInfo, PrivateExtractIconsW, ICONINFO,
    };
    const SIZE: i32 = 128;
    const PIXELS: usize = (SIZE * SIZE) as usize;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    if wide.len() > 260 {
        return None; // limite de PrivateExtractIconsW
    }

    // SAFETY : chaque objet GDI obtenu est libéré avant la sortie ; les tampons ont la taille
    // annoncée à GetDIBits (SIZE × SIZE pixels de 4 octets).
    unsafe {
        let mut icon = std::ptr::null_mut();
        let mut id = 0;
        let count = PrivateExtractIconsW(wide.as_ptr(), 0, SIZE, SIZE, &mut icon, &mut id, 1, 0);
        if count == 0 || count == u32::MAX || icon.is_null() {
            return None;
        }
        let mut info: ICONINFO = std::mem::zeroed();
        let known = GetIconInfo(icon, &mut info) != 0;
        let mut image = None;
        if known {
            let read = |bitmap: HBITMAP| -> Option<Vec<u8>> {
                let mut format: BITMAPINFO = std::mem::zeroed();
                format.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: SIZE,
                    biHeight: -SIZE, // de haut en bas
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..std::mem::zeroed()
                };
                let mut bytes = vec![0_u8; PIXELS * 4];
                let screen = GetDC(std::ptr::null_mut());
                let lines = GetDIBits(
                    screen,
                    bitmap,
                    0,
                    SIZE as u32,
                    bytes.as_mut_ptr().cast(),
                    &mut format,
                    DIB_RGB_COLORS,
                );
                ReleaseDC(std::ptr::null_mut(), screen);
                (lines == SIZE).then_some(bytes)
            };
            if !info.hbmColor.is_null() {
                if let Some(mut pixels) = read(info.hbmColor) {
                    // Vieilles icônes sans transparence : elle est dans le masque.
                    if pixels.chunks_exact(4).all(|p| p[3] == 0) {
                        let mask = read(info.hbmMask).unwrap_or_else(|| vec![0; PIXELS * 4]);
                        for (pixel, hidden) in pixels.chunks_exact_mut(4).zip(mask.chunks_exact(4))
                        {
                            pixel[3] = if hidden[0] == 0 { 255 } else { 0 };
                        }
                    }
                    for pixel in pixels.chunks_exact_mut(4) {
                        pixel.swap(0, 2); // BGRA → RGBA
                    }
                    image = Some(ColorImage::from_rgba_unmultiplied(
                        [SIZE as usize, SIZE as usize],
                        &pixels,
                    ));
                }
            }
            for bitmap in [info.hbmColor, info.hbmMask] {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
            }
        }
        DestroyIcon(icon);
        image
    }
}

#[cfg(not(windows))]
fn exe_icon(_: &Path) -> Option<ColorImage> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dominant_color_ignores_white_and_transparent_pixels() {
        let mut image = ColorImage::filled([10, 10], Color32::WHITE);
        image.pixels[..50].fill(Color32::TRANSPARENT);
        image.pixels[50..70].fill(Color32::from_rgb(200, 30, 30));
        assert_eq!(dominant(&image), Color32::from_rgb(200, 30, 30));
        let grey = ColorImage::filled([10, 10], Color32::GRAY);
        assert_eq!(dominant(&grey), Color32::from_rgb(0x7c, 0x88, 0x9e));
    }

    #[test]
    fn steam_id_never_leaves_the_cache_folder() {
        assert!(steam_cover("..").is_none());
        assert!(steam_cover("").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn windows_explorer_has_an_icon() {
        let root = std::env::var("SystemRoot").unwrap();
        let icon = exe_icon(&Path::new(&root).join("explorer.exe")).unwrap();
        assert_eq!(icon.size, [128, 128]);
        assert!(icon.pixels.iter().any(|p| p.a() == 255));
        assert!(icon.pixels.iter().any(|p| p.a() == 0));
    }
}
