# Image Scraper

> **Rust-based image scraper** — paste a webpage URL to find, preview, and save its images.

<p align="center">
  <img src="./image.png" alt="Image Scraper showing saved image previews" width="760">
</p>

## Quick start on Windows

1. Download the project from GitHub using **Code → Download ZIP**, then extract it (or clone the repository).
2. Open the project folder and double-click `start-app.bat`.
3. If Rust is missing, the launcher asks before downloading the official Rust installer. If the required C++ build tools are missing, it can offer to install them through `winget` (this can use several GB of disk space).
4. The launcher builds the app and its Rust dependencies, creates a desktop shortcut with the black **IS** icon, and opens the app without leaving a terminal window open.

The first build may take a few minutes. Later, use the **Image Scraper** desktop shortcut to open the app.

## How to use

1. Paste the URL of a webpage into **Page URL**.
2. Click **Scrape images** and wait for the page's images to download.
3. Browse the image previews, with each image's name and size shown below it.
4. Click **Open folder** to view the saved images.

Images are saved in your Downloads folder, inside a new folder named after the webpage. Existing folders are not overwritten; a numbered suffix is added when needed.

## What it supports

- Scrapes a single webpage; it does not crawl linked pages.
- Finds images referenced in the page HTML. Images inserted later by JavaScript may not be detected.
- Processes up to 50 image links, with limits of 5 MB per webpage, 8 MB per image, and 100 MB total.
- Supports JPEG, PNG, GIF, and WebP images.
- Does not sign in or bypass paywalls or access controls.

Only download images you have permission to use, and follow the website's terms.

## Run from source

Install Rust, open a terminal in the project folder, and run:

```powershell
cargo run --release
```

Cargo downloads the dependencies and builds the native desktop app locally.
