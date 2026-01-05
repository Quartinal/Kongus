// Cargo.toml dependencies:
// [dependencies]
// serde = { version = "1.0", features = ["derive"] }
// serde_json = "1.0"

use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct Point {
    x: f64,
    y: f64,
    on_curve: bool,
}

#[derive(Debug, Deserialize)]
struct Contour {
    start: usize,
    stop: usize,
}

#[derive(Debug, Deserialize)]
struct GlyphData {
    name: String,
    advance_width: f64,
    points: Vec<Point>,
    contours: Vec<Contour>,
}

#[derive(Debug, Deserialize)]
struct FontMetrics {
    em_size: f64,
    ascender: f64,
    descender: f64,
    cap_height: f64,
    x_height: f64,
}

#[derive(Debug, Deserialize)]
struct FontDataFile {
    metrics: FontMetrics,
    glyphs: HashMap<String, GlyphData>,
    kerning: HashMap<String, f64>,
}

fn build_font(json_path: &Path, output_path: &Path, font_name: &str, weight_class: u16) -> Result<(), Box<dyn std::error::Error>> {
    println!("Loading font data from {:?}", json_path);
    
    let json_content = fs::read_to_string(json_path)?;
    let font_data: FontDataFile = serde_json::from_str(&json_content)?;
    
    println!("✓ Font data loaded successfully");
    println!("  Glyphs: {}", font_data.glyphs.len());
    
    // Generate Python script
    let subfamily = match weight_class {
        500 => "Medium",
        600 => "Semibold", 
        700 => "Bold",
        _ => "Regular"
    };
    
    let mut py = String::new();
    
    // Header
    py.push_str("#!/usr/bin/env python3\n");
    py.push_str("from fontTools.fontBuilder import FontBuilder\n");
    py.push_str("from fontTools.pens.ttGlyphPen import TTGlyphPen\n\n");
    
    // Create builder
    py.push_str("fb = FontBuilder(1000, isTTF=True)\n");
    
    // Glyph order
    py.push_str("fb.setupGlyphOrder([\".notdef\"");
    for name in font_data.glyphs.keys() {
        py.push_str(&format!(", \"{}\"", name));
    }
    py.push_str("])\n\n");
    
    // Character map
    py.push_str("fb.setupCharacterMap({\n");
    for (name, _) in &font_data.glyphs {
        match name.as_str() {
            "a" => py.push_str("    ord('a'): 'a',\n"),
            "e" => py.push_str("    ord('e'): 'e',\n"),
            "n" => py.push_str("    ord('n'): 'n',\n"),
            "o" => py.push_str("    ord('o'): 'o',\n"),
            "space" => py.push_str("    ord(' '): 'space',\n"),
            _ => {}
        }
    }
    py.push_str("})\n\n");
    
    // Glyphs
    py.push_str("glyphs = {}\n");
    py.push_str("metrics = {}\n\n");
    
    // .notdef
    py.push_str("pen = TTGlyphPen(None)\n");
    py.push_str("pen.moveTo((50, 0))\n");
    py.push_str("pen.lineTo((50, 700))\n");
    py.push_str("pen.lineTo((450, 700))\n");
    py.push_str("pen.lineTo((450, 0))\n");
    py.push_str("pen.closePath()\n");
    py.push_str("glyphs[\".notdef\"] = pen.glyph()\n");
    py.push_str("metrics[\".notdef\"] = (500, 50)\n\n");
    
    // User glyphs
    let scale = 1.0;
    for (name, glyph) in &font_data.glyphs {
        // Skip space (empty glyph with special handling)
        if name == "space" {
            py.push_str("# Space glyph (empty)\n");
            py.push_str("pen = TTGlyphPen(None)\n");
            py.push_str("glyphs[\"space\"] = pen.glyph()\n");
            py.push_str("metrics[\"space\"] = (250, 0)\n\n");
            continue;
        }
        
        py.push_str(&format!("# Glyph: {}\n", name));
        py.push_str("pen = TTGlyphPen(None)\n");
        
        for contour in &glyph.contours {
            let pts = &glyph.points[contour.start-1..contour.stop];
            if let Some(first) = pts.first() {
                py.push_str(&format!("pen.moveTo(({:.1}, {:.1}))\n", first.x * scale, first.y * scale));
                
                let mut i = 1;
                while i < pts.len() {
                    let pt = &pts[i];
                    if pt.on_curve {
                        py.push_str(&format!("pen.lineTo(({:.1}, {:.1}))\n", pt.x * scale, pt.y * scale));
                        i += 1;
                    } else {
                        if i + 1 < pts.len() {
                            let ctrl = pt;
                            let end = &pts[i + 1];
                            py.push_str(&format!("pen.qCurveTo(({:.1}, {:.1}), ({:.1}, {:.1}))\n",
                                ctrl.x * scale, ctrl.y * scale, end.x * scale, end.y * scale));
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
                py.push_str("pen.closePath()\n");
            }
        }
        
        let adv = (glyph.advance_width * scale) as i32;
        py.push_str(&format!("glyphs[\"{}\"] = pen.glyph()\n", name));
        py.push_str(&format!("metrics[\"{}\"] = ({}, 50)\n\n", name, adv));
    }
    
    // Setup tables
    py.push_str("fb.setupGlyf(glyphs)\n");
    py.push_str("fb.setupHorizontalMetrics(metrics)\n\n");
    
    py.push_str(&format!("fb.setupHorizontalHeader(ascent={}, descent={})\n",
        font_data.metrics.ascender as i32, font_data.metrics.descender as i32));
    
    py.push_str("fb.setupNameTable({\n");
    py.push_str(&format!("    1: \"{}\",\n", font_name));
    py.push_str(&format!("    2: \"{}\",\n", subfamily));
    py.push_str(&format!("    4: \"{} {}\",\n", font_name, subfamily));
    py.push_str(&format!("    6: \"{}-{}\",\n", font_name.replace(" ", ""), subfamily));
    py.push_str("})\n\n");
    
    py.push_str(&format!("fb.setupOS2(sTypoAscender={}, sTypoDescender={}, usWeightClass={}, fsType=0)\n",
        font_data.metrics.ascender as i32, font_data.metrics.descender as i32, weight_class));
    
    py.push_str("fb.setupPost()\n");
    py.push_str("fb.setupHead(unitsPerEm=1000)\n\n");
    
    // Get absolute path for output
    let abs_output = std::env::current_dir()?.join(output_path);
    
    py.push_str(&format!("output_file = \"{}\"\n", abs_output.display()));
    py.push_str("fb.save(output_file)\n");
    py.push_str("print(f\"✓ Font saved to {output_file}\")\n");
    
    let script_path = output_path.with_extension("py");
    fs::write(&script_path, py)?;
    
    println!("✓ Generated script: {:?}", script_path);
    
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("═══════════════════════════════════════");
    println!("  Font Build Script Generator");
    println!("═══════════════════════════════════════\n");
    
    let font_dir = Path::new("./font_data");
    let output_dir = Path::new("./output");
    
    fs::create_dir_all(output_dir)?;
    
    let weights = vec![
        ("regular", "Kongus", 400),
        ("medium", "Kongus", 500),
        ("semibold", "Kongus", 600),
        ("bold", "Kongus", 700),
    ];
    
    let mut scripts = Vec::new();
    
    for (weight_name, font_name, weight_class) in weights {
        let json_file = font_dir.join(format!("font_{}.json", weight_name));
        let ttf_file = output_dir.join(format!("Kongus-{}.ttf", 
            weight_name.chars().next().unwrap().to_uppercase().to_string() + &weight_name[1..]
        ));
        
        if json_file.exists() {
            println!("\nProcessing {}...", weight_name);
            match build_font(&json_file, &ttf_file, font_name, weight_class) {
                Ok(_) => {
                    println!("✓ Success");
                    scripts.push(ttf_file.with_extension("py"));
                }
                Err(e) => eprintln!("✗ Error: {}", e),
            }
        } else {
            println!("⚠ Skipping {} (not found)", weight_name);
        }
    }
    
    println!("\n═══════════════════════════════════════");
    println!("  Complete!");
    println!("═══════════════════════════════════════");
    
    if !scripts.is_empty() {
        println!("\nRun these:");
        for s in scripts {
            println!("  python3 {}", s.display());
        }
    }
    
    Ok(())
}