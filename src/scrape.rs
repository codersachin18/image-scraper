use anyhow::{anyhow, bail, Context, Result};
use image::ImageReader;
use reqwest::blocking::{Client, Response};
use scraper::{Html, Selector};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::{Cursor, Read, Write},
    path::PathBuf,
    time::Duration,
};
use url::Url;

const MAX_PAGE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 100 * 1024 * 1024;
const MAX_IMAGES: usize = 50;
const MAX_IMAGE_PIXELS: u64 = 40_000_000;

pub struct DownloadedImage {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

pub struct ScrapeResult {
    pub output_folder: PathBuf,
    pub images: Vec<DownloadedImage>,
    pub warnings: Vec<String>,
}

pub fn scrape_page(page_url: &str) -> Result<ScrapeResult> {
    let page_url = Url::parse(page_url).context("Enter a valid webpage URL.")?;
    if !matches!(page_url.scheme(), "http" | "https") {
        bail!("Only HTTP and HTTPS webpage URLs are supported.");
    }

    let client = Client::builder()
        .user_agent("ImgScrapper/0.1 (single-page image downloader)")
        .timeout(Duration::from_secs(20))
        .build()
        .context("Could not create the HTTP client.")?;

    let page_response = client
        .get(page_url.clone())
        .send()
        .context("Could not fetch the webpage.")?
        .error_for_status()
        .context("The webpage returned an unsuccessful HTTP status.")?;
    ensure_length_limit(&page_response, MAX_PAGE_BYTES, "The webpage is too large.")?;
    let final_page_url = page_response.url().clone();
    let page_bytes =
        read_limited(page_response, MAX_PAGE_BYTES).context("Could not read the webpage.")?;
    let html = String::from_utf8_lossy(&page_bytes);
    let document = Html::parse_document(&html);
    let page_title = page_title(&document, &final_page_url);
    let image_urls = extract_image_urls(&document, &final_page_url)?;

    if image_urls.is_empty() {
        bail!("No directly referenced images were found in the page HTML.");
    }

    let found_count = image_urls.len();
    let mut warnings = if found_count > MAX_IMAGES {
        vec![format!(
            "Found {found_count} image links; processed only the first {MAX_IMAGES}."
        )]
    } else {
        Vec::new()
    };
    let mut downloaded_images = Vec::new();
    let mut total_bytes = 0usize;

    for (index, image_url) in image_urls.into_iter().take(MAX_IMAGES).enumerate() {
        let downloaded = match download_image(&client, &image_url) {
            Ok(image) => image,
            Err(error) => {
                warnings.push(format!("{}: {error}", image_url));
                continue;
            }
        };

        if total_bytes.saturating_add(downloaded.bytes.len()) > MAX_TOTAL_BYTES {
            warnings.push("Stopped at the 100 MB total download limit.".to_owned());
            break;
        }

        let file_name = format!("image-{:03}.{}", index + 1, downloaded.extension);
        total_bytes += downloaded.bytes.len();
        downloaded_images.push(DownloadedImage {
            file_name,
            bytes: downloaded.bytes,
        });
    }

    if downloaded_images.is_empty() {
        bail!(
            "No supported images could be downloaded. Check the URL and image access; details: {}",
            warnings
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ")
        );
    }

    let output_folder = create_output_folder(&page_title)?;
    let mut images = Vec::new();
    for image in downloaded_images {
        let path = output_folder.join(&image.file_name);
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) => {
                warnings.push(format!("Could not save {}: {error}", image.file_name));
                continue;
            }
        };
        if let Err(error) = file.write_all(&image.bytes) {
            let cleanup = fs::remove_file(&path);
            let cleanup_note = cleanup
                .err()
                .map(|cleanup_error| {
                    format!(" (partial file cleanup also failed: {cleanup_error})")
                })
                .unwrap_or_default();
            warnings.push(format!(
                "Could not finish saving {}: {error}{cleanup_note}",
                image.file_name
            ));
            continue;
        }

        images.push(image);
    }

    if images.is_empty() {
        bail!("Images were downloaded but could not be saved to the Downloads folder.");
    }

    Ok(ScrapeResult {
        output_folder,
        images,
        warnings,
    })
}

struct FetchedImage {
    extension: &'static str,
    bytes: Vec<u8>,
}

fn download_image(client: &Client, url: &Url) -> Result<FetchedImage> {
    let response = client
        .get(url.clone())
        .send()
        .with_context(|| format!("request failed: {}", url))?
        .error_for_status()
        .with_context(|| format!("server returned an unsuccessful status: {}", url))?;
    ensure_length_limit(
        &response,
        MAX_IMAGE_BYTES,
        "image exceeds the 8 MB size limit",
    )?;
    let bytes = read_limited(response, MAX_IMAGE_BYTES)
        .with_context(|| format!("could not read image: {}", url))?;
    if bytes.is_empty() {
        bail!("empty response");
    }

    let reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .context("unsupported image format")?;
    let dimensions = reader.into_dimensions().context("invalid image data")?;
    let pixels = u64::from(dimensions.0) * u64::from(dimensions.1);
    if pixels > MAX_IMAGE_PIXELS {
        bail!("image dimensions exceed the preview safety limit");
    }
    let format = image::guess_format(&bytes).context("unsupported image format")?;
    let extension = format
        .extensions_str()
        .first()
        .copied()
        .context("unsupported image format")?;

    Ok(FetchedImage { extension, bytes })
}

fn extract_image_urls(document: &Html, page_url: &Url) -> Result<Vec<Url>> {
    let image_selector = Selector::parse("img").map_err(|error| anyhow!("{error}"))?;
    let meta_selector = Selector::parse("meta[property='og:image'], meta[name='twitter:image']")
        .map_err(|error| anyhow!("{error}"))?;
    let mut urls = Vec::new();
    let mut seen = HashSet::new();

    for image in document.select(&image_selector) {
        for attribute in ["src", "data-src", "data-original", "data-lazy-src"] {
            if let Some(source) = image.value().attr(attribute) {
                push_image_url(source, page_url, &mut seen, &mut urls);
            }
        }
        if let Some(srcset) = image.value().attr("srcset") {
            if let Some(source) = srcset
                .split(',')
                .next()
                .and_then(|candidate| candidate.split_whitespace().next())
            {
                push_image_url(source, page_url, &mut seen, &mut urls);
            }
        }
    }

    for meta in document.select(&meta_selector) {
        if let Some(source) = meta.value().attr("content") {
            push_image_url(source, page_url, &mut seen, &mut urls);
        }
    }

    Ok(urls)
}

fn push_image_url(source: &str, page_url: &Url, seen: &mut HashSet<String>, urls: &mut Vec<Url>) {
    if let Ok(url) = page_url.join(source.trim()) {
        if matches!(url.scheme(), "http" | "https") && seen.insert(url.as_str().to_owned()) {
            urls.push(url);
        }
    }
}

fn page_title(document: &Html, page_url: &Url) -> String {
    let selector = Selector::parse("title").ok();
    let title = selector
        .as_ref()
        .and_then(|selector| document.select(selector).next())
        .map(|element| element.text().collect::<String>())
        .unwrap_or_default();
    let title = safe_folder_name(&title);
    if title.is_empty() {
        safe_folder_name(page_url.host_str().unwrap_or("scraped-images"))
    } else {
        title
    }
}

fn safe_folder_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if character.is_control() || r#"<>:"/\|?*"#.contains(character) {
                ' '
            } else {
                character
            }
        })
        .take(70)
        .collect();
    let cleaned = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches('.')
        .to_owned();
    if matches!(
        cleaned.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

fn create_output_folder(page_title: &str) -> Result<PathBuf> {
    let downloads = dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .context("Could not locate your Downloads folder.")?;
    fs::create_dir_all(&downloads).context("Could not access your Downloads folder.")?;
    let base_name = if page_title.is_empty() {
        "scraped-images"
    } else {
        page_title
    };

    for suffix in 1..=999 {
        let folder_name = if suffix == 1 {
            base_name.to_owned()
        } else {
            format!("{base_name} ({suffix})")
        };
        let folder = downloads.join(folder_name);
        match fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error).context("Could not create the image folder."),
        }
    }

    bail!("Could not find an unused folder name in Downloads.")
}

fn ensure_length_limit(response: &Response, max_bytes: u64, message: &str) -> Result<()> {
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes)
    {
        bail!("{message}");
    }
    Ok(())
}

fn read_limited(mut response: Response, max_bytes: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    response
        .by_ref()
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        bail!("response exceeded the size limit");
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::safe_folder_name;

    #[test]
    fn folder_name_removes_windows_path_characters() {
        assert_eq!(safe_folder_name(r#"my: page/name?"#), "my page name");
    }

    #[test]
    fn folder_name_avoids_windows_reserved_names() {
        assert_eq!(safe_folder_name("CON"), "_CON");
    }
}
