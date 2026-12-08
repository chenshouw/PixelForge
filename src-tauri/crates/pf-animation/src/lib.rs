//! 能力层：动图帧序列与时间轴。允许复用 codec/image/annotation 的基础能力。

use pf_codec::CodecRegistry;
use pf_core::{ImageFormat, Layer, PfError, PfResult};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DynamicFormat {
    Gif,
    Apng,
    Webp,
    Avif,
}

impl From<DynamicFormat> for ImageFormat {
    fn from(value: DynamicFormat) -> Self {
        match value {
            DynamicFormat::Gif => Self::Gif,
            DynamicFormat::Apng => Self::Apng,
            DynamicFormat::Webp => Self::Webp,
            DynamicFormat::Avif => Self::Avif,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayDirection {
    Forward,
    Reverse,
    PingPong,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub source: PathBuf,
    pub delay_ms: u32,
    pub layers: Vec<Layer>,
    pub skipped: bool,
}

#[derive(Debug, Clone)]
pub struct Timeline {
    pub loop_count: u32,
    pub direction: PlayDirection,
    pub speed: f32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct FrameSequence {
    pub frames: Vec<Frame>,
    pub timeline: Timeline,
}

/// 将帧内矢量图层映射到输出画布像素坐标。
pub fn frame_layer_pixels(layer: &Layer, timeline: &Timeline) -> PfResult<(f32, f32, f32, f32)> {
    pf_annotation::denormalize(layer.rect, timeline.width, timeline.height)
}

pub fn validate(sequence: &FrameSequence) -> PfResult<()> {
    if sequence.frames.iter().all(|frame| frame.skipped) {
        return Err(PfError::InvalidInput("动图没有可导出的帧".into()));
    }
    if sequence.timeline.speed <= 0.0 {
        return Err(PfError::InvalidInput("播放速度必须大于 0".into()));
    }
    pf_image::resize_dimensions(
        sequence.timeline.width,
        sequence.timeline.height,
        None,
        None,
    )?;
    Ok(())
}

/// P5 接入流式编码；P0 只完成目标格式可写性校验。
pub fn build_animation(
    sequence: &FrameSequence,
    format: DynamicFormat,
    registry: &CodecRegistry,
) -> PfResult<()> {
    validate(sequence)?;
    let image_format = ImageFormat::from(format);
    if !registry.can_write(image_format) {
        return Err(PfError::UnsupportedFormat(format!("{image_format:?}")));
    }
    Err(PfError::UnsupportedFormat("动图编码器将在 P5 阶段接入".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_sequence_is_rejected() {
        let sequence = FrameSequence {
            frames: vec![],
            timeline: Timeline {
                loop_count: 0,
                direction: PlayDirection::Forward,
                speed: 1.0,
                width: 720,
                height: 720,
            },
        };
        assert!(validate(&sequence).is_err());
    }
}
