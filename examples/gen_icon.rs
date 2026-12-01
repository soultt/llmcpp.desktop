use image::{ImageBuffer, Rgba, ImageFormat};
use std::io::Cursor;

fn main() {
    // Create a simple 32x32 icon with "LL" text-like design
    let mut img = ImageBuffer::new(32, 32);
    let bg_color = Rgba([74u8, 108u8, 247u8, 255u8]); // ACCENT color #4A6CF7
    let fg_color = Rgba([255u8, 255u8, 255u8, 255u8]);

    for y in 0..32 {
        for x in 0..32 {
            // Rounded rect background
            let dx = (x as f32 - 15.5).abs();
            let dy = (y as f32 - 15.5).abs();
            if dx < 14.0 && dy < 14.0 {
                let corner_dist = ((dx - 10.0).max(0.0).powi(2) + (dy - 10.0).max(0.0).powi(2)).sqrt();
                if corner_dist < 4.0 {
                    img.put_pixel(x, y, Rgba([0u8, 0u8, 0u8, 0u8]));
                } else {
                    img.put_pixel(x, y, bg_color);
                }
            } else {
                img.put_pixel(x, y, Rgba([0u8, 0u8, 0u8, 0u8]));
            }
        }
    }

    // Draw simple "LL" - two vertical bars
    for y in 8..24 {
        img.put_pixel(10, y, fg_color);
        img.put_pixel(11, y, fg_color);
        img.put_pixel(19, y, fg_color);
        img.put_pixel(20, y, fg_color);
    }
    // Bottom bar connecting
    for x in 10..21 {
        img.put_pixel(x, 23, fg_color);
    }

    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png).unwrap();
    std::fs::write("assets/icon.png", &buf).unwrap();
    println!("Icon saved to assets/icon.png");
}
