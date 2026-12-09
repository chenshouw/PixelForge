//! 生成四种场景预设的检查样本。
//!
//! 运行：cargo run -p pf-image --example preset_samples -- <输出目录>
//! 仅用于开发验收，不属于应用运行路径。

use pf_core::{PixelImage, PfResult};
use pf_image::{PresetStyle, ScenePreset};

fn main() -> PfResult<()> {
    let output_dir = std::env::args().nth(1).unwrap_or_else(|| "target/preset-samples".into());
    std::fs::create_dir_all(&output_dir)?;
    let mut image = PixelImage::from_rgba(320, 200, vec![0; 320 * 200 * 4])?;
    for y in 0..200 {
        for x in 0..320 {
            image.set_pixel_unchecked(x, y, [
                (x * 255 / 320) as u8,
                (y * 255 / 200) as u8,
                ((x + y) * 120 / 520) as u8,
                255,
            ]);
        }
    }
    for preset in [ScenePreset::Blog, ScenePreset::Readme, ScenePreset::Ppt, ScenePreset::Chat] {
        let style = PresetStyle::defaults(preset);
        let layout = pf_image::preset_layout(image.width(), image.height(), &style)?;
        let output = pf_image::compose_preset(&image, &style, layout)?;
        let bytes = pf_codec_png(&output)?;
        let path = std::path::Path::new(&output_dir).join(format!("{}.png", preset.id()));
        std::fs::write(&path, bytes)?;
        println!("{}: {}x{} -> {}", preset.id(), output.width(), output.height(), path.display());
    }
    Ok(())
}

fn pf_codec_png(image: &PixelImage) -> PfResult<Vec<u8>> {
    // 示例不依赖 pf-codec（能力层之间禁止互相依赖），直接用 image 编码。
    let buffer = image::RgbaImage::from_raw(
        image.width(),
        image.height(),
        image.as_rgba().to_vec(),
    ).expect("PixelImage 缓冲区已校验");
    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(buffer)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|error| pf_core::PfError::IoError(error.to_string()))?;
    Ok(cursor.into_inner())
}
