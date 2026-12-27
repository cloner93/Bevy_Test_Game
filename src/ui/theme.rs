//! Shared UI color palette, button styling, scroll helpers, image builders, and keycap chips.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::ScrollPosition;

pub const PANEL_BG: Color = Color::srgba(0.05, 0.07, 0.11, 0.90);
pub const PANEL_BG_SOLID: Color = Color::srgba(0.05, 0.07, 0.11, 0.93);
pub const BTN_NORMAL: Color = Color::srgba(0.17, 0.21, 0.30, 0.95);
pub const BTN_HOVER: Color = Color::srgba(0.26, 0.34, 0.47, 0.98);
pub const BTN_PRESS: Color = Color::srgba(0.36, 0.46, 0.63, 1.0);
pub const BTN_ACCENT: Color = Color::srgba(0.17, 0.48, 0.31, 0.96);
pub const BTN_ACCENT_HOVER: Color = Color::srgba(0.24, 0.60, 0.39, 1.0);
pub const SECTION_COLOR: Color = Color::srgb(0.62, 0.80, 1.0);
pub const BORDER_SUBTLE: Color = Color::srgba(0.45, 0.56, 0.72, 0.50);

/// Resolves standard interactive button background color from hover/press/accent state.
#[inline]
pub const fn button_bg_color(is_accent: bool, hovered: bool, pressed: bool) -> Color {
    if pressed {
        BTN_PRESS
    } else if hovered {
        if is_accent {
            BTN_ACCENT_HOVER
        } else {
            BTN_HOVER
        }
    } else if is_accent {
        BTN_ACCENT
    } else {
        BTN_NORMAL
    }
}

/// Creates a crisp nearest-neighbor `Rgba8UnormSrgb` UI texture pre-filled with `fill`.
pub fn create_nearest_rgba_image(width: usize, height: usize, fill: [u8; 4]) -> Image {
    let mut img = Image::new_fill(
        Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &fill,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::nearest();
    img
}

/// Applies mouse-wheel vertical scrolling to a scrollable UI container and returns `(visible_h, content_h, max_scroll)`.
pub fn apply_vertical_scroll(
    scroll: &AccumulatedMouseScroll,
    scroll_pos: &mut ScrollPosition,
    computed: &ComputedNode,
    line_px: f32,
    extra_delta_y: f32,
) -> (f32, f32, f32) {
    let inv_scale = computed.inverse_scale_factor();
    let visible_h = computed.size().y * inv_scale;
    let content_h = computed.content_size().y * inv_scale;
    let max_scroll = (content_h - visible_h).max(0.0);

    let wheel_dy = match scroll.unit {
        MouseScrollUnit::Line => -scroll.delta.y * line_px,
        MouseScrollUnit::Pixel => -scroll.delta.y,
    };

    scroll_pos.y = (scroll_pos.y + wheel_dy + extra_delta_y).clamp(0.0, max_scroll);
    (visible_h, content_h, max_scroll)
}

/// Spawns a single keycap badge plus action description (reused across HUD, Map, and Settings).
pub fn spawn_key_chip(parent: &mut ChildSpawnerCommands, key: &str, desc: &str) {
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(5.0),
            ..default()
        })
        .with_children(|item| {
            item.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(Color::srgba(0.62, 0.76, 0.96, 0.55)),
                BackgroundColor(Color::srgba(0.16, 0.22, 0.34, 0.92)),
            ))
            .with_children(|cap| {
                cap.spawn((
                    Text::new(key),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });

            item.spawn((
                Text::new(desc),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.82, 0.88, 0.96)),
            ));
        });
}

/// Spawns a wrapping row of styled keyboard shortcut badges.
pub fn spawn_key_helper_grid(parent: &mut ChildSpawnerCommands, entries: &[(&str, &str)]) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(10.0),
            row_gap: Val::Px(5.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|grid| {
            for &(key, desc) in entries {
                spawn_key_chip(grid, key, desc);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_rgba_image_has_expected_dimensions_and_fill() {
        let img = create_nearest_rgba_image(16, 8, [10, 20, 30, 255]);
        assert_eq!(img.texture_descriptor.size.width, 16);
        assert_eq!(img.texture_descriptor.size.height, 8);
        let data = img.data.as_ref().expect("image must hold pixel buffer");
        assert_eq!(data.len(), 16 * 8 * 4);
        assert_eq!(&data[0..4], &[10, 20, 30, 255]);
    }
}
