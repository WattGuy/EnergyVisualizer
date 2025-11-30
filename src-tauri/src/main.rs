#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod models;

use tauri::Manager;
use models::*;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::error::Error;
use std::fs::File;
use std::io::Read;
use std::path::{ Path, PathBuf };
use std::sync::{ Arc };
use tokio::sync::RwLock;

use app_dirs2::{ app_root, AppDataType, AppInfo };
use polars::prelude::*;
use serde::{ Serialize };
use base64::{ Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD };

use crate::models::ToDataFrameVec;

const APP_NAME: &str = "EnergyVisualizer";
const APP_AUTHOR: &str = "WattGuy";
const DEFAULT_SCREEN_NAME: &str = "screen.yml";
const DEFAULT_MAP_NAME: &str = "map.png";

#[derive(Debug, Default)]
pub struct AppState {
    processed_data: ProcessedData,
    map_data: MapData,
}

#[derive(Debug, Default, Serialize, Clone)]
pub struct MapData {
    encoded_image: Option<String>,
    map_error: Option<String>,
}

fn main() {
    tauri::Builder::default()
        .manage(Arc::new(RwLock::new(AppState::default())))
        .invoke_handler(tauri::generate_handler![
            get_initial_config,
            save_file_async,
            load_map_as_base64_async,
            load_and_process_data_async
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn get_config_dir() -> PathBuf {
    let app_info = AppInfo { name: APP_NAME, author: APP_AUTHOR };
    app_root(AppDataType::UserConfig, &app_info).unwrap_or_else(|_| std::env::temp_dir())
}

#[tauri::command]
fn get_initial_config() -> (String, String) {
    let config_dir = get_config_dir();
    std::fs::create_dir_all(&config_dir).ok();
    let screen_file = init_resource(&config_dir, DEFAULT_SCREEN_NAME, "screen.yml");
    let map_file = init_resource(&config_dir, DEFAULT_MAP_NAME, "map.png");
    (screen_file.to_string_lossy().to_string(), map_file.to_string_lossy().to_string())
}

#[tauri::command]
async fn save_file_async(config_dir: String, contents_base64: String) -> Result<String, String> {
    let target_dir = if config_dir.trim().is_empty() || config_dir == "." { get_config_dir() } else { PathBuf::from(&config_dir) };
    let save_path = target_dir.join(DEFAULT_SCREEN_NAME);
    let clean_base64 = if let Some(idx) = contents_base64.find(',') { &contents_base64[idx+1..] } else { &contents_base64 };
    let bytes = BASE64_STANDARD.decode(clean_base64).map_err(|e| e.to_string())?;
    std::fs::write(&save_path, bytes).map_err(|e| e.to_string())?;
    Ok(save_path.to_string_lossy().to_string())
}

#[tauri::command]
async fn load_map_as_base64_async(state: tauri::State<'_, Arc<RwLock<AppState>>>, map_path: String) -> Result<MapData, String> {
    let result = load_map_data_internal(&map_path).unwrap_or_else(|e| MapData { encoded_image: None, map_error: Some(e.to_string()) });
    let mut app_state = state.write().await;
    app_state.map_data = result.clone();
    Ok(result)
}

#[tauri::command]
async fn load_and_process_data_async(
    state: tauri::State<'_, Arc<RwLock<AppState>>>,
    screen_file: String, cell_size: u32
) -> Result<ProcessedData, String> {
    println!(">>> [Start] Loading: {}", screen_file);
    let processing_task = tokio::task::spawn_blocking(move || {
        let yaml_content = std::fs::read_to_string(&screen_file).map_err(|e| format!("Read Error: {}", e))?;
        let data: AppData = serde_yaml::from_str(&yaml_content).map_err(|e| format!("YAML Error: {}", e))?;

        let regions_data = process_regions_data_rust(&data)?;
        let b = &regions_data.bounds;

        let d_count = regions_data.players_df.iter().filter(|p| p.driver).count();
        println!(">>> Players: {}, Drivers found: {}, Bounds: X=[{}..{}]", regions_data.players_df.len(), d_count, b.min_x, b.max_x);

        let heatmap_data = if cell_size > 0 {
            process_heatmap_data_rust(&regions_data.players_df, b.min_x, b.max_x, b.min_z, b.max_z, cell_size)?
        } else { ProcessedHeatmapData::default() };

        Ok(ProcessedData { regions_data: Some(regions_data), heatmap_data: Some(heatmap_data), error: None })
            as Result<ProcessedData, Box<dyn std::error::Error + Send + Sync>>
    });

    let result = match processing_task.await {
        Ok(Ok(data)) => data,
        Ok(Err(e)) => ProcessedData { error: Some(format!("{}", e)), ..Default::default() },
        Err(e) => ProcessedData { error: Some(format!("Panic: {}", e)), ..Default::default() }
    };

    let mut app_state = state.write().await;
    app_state.processed_data = result.clone();
    Ok(result)
}

fn init_resource(config_dir: &Path, def_name: &str, def_path: &str) -> PathBuf {
    let res = config_dir.join(def_name);
    if res.exists() { res } else { PathBuf::from(def_path) }
}

fn load_map_data_internal(map_path: &str) -> Result<MapData, String> {
    let mut file = File::open(map_path).map_err(|e| e.to_string())?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer).map_err(|e| e.to_string())?;
    Ok(MapData { encoded_image: Some(format!("data:image/png;base64,{}", BASE64_STANDARD.encode(&buffer))), map_error: None })
}

fn parse_coords_f64(coord_str: &str) -> Option<(f64, f64)> {
    let parts: Vec<&str> = coord_str.split(',').collect();
    if parts.len() < 2 { return None; }
    let c1 = parts[0].trim().trim_start_matches('[');
    let c2 = parts[1].trim().trim_end_matches(']');
    let x = c1.parse::<f64>().ok()?;
    let z = c2.parse::<f64>().ok()?;
    Some((x, z))
}

fn parse_bool_fuzzy(s: &str) -> bool {
    let v = s.trim().to_lowercase();
    v == "true" || v == "yes" || v == "1" || v == "on"
}

fn calculate_color_idx(id: &str) -> usize {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    let hash = hasher.finish();
    // Оставляем 0 для прозрачности
    (hash % 1000) as usize + 1
}

// --- LOGIC ---

fn process_regions_data_rust(data: &AppData) -> Result<ProcessedRegionsData, Box<dyn Error + Send + Sync>> {
    let mut _sections = Vec::new();
    let mut _players = Vec::new();

    if let Some(rm) = &data.regions {
        for (rid, rdata) in rm {
            if let Some(s_vec) = &rdata.sections {
                for s_str in s_vec {
                    if let Some((x, z)) = parse_coords_f64(s_str) {
                        _sections.push(SectionPoint { x: x as i32, z: z as i32, id: rid.clone() });
                    }
                }
            }

            let players_val = &rdata.players;
            if !players_val.is_null() {
                if let Some(p_list) = players_val.as_sequence() {
                    for p_item in p_list {
                        if let Some(p_str) = p_item.as_str() {
                            let clean = p_str.replace("[", "").replace("]", "");
                            let parts: Vec<&str> = clean.split(',').map(|s| s.trim()).collect();
                            if parts.len() >= 3 {
                                let name = parts[0].to_string();
                                if let (Ok(x), Ok(z)) = (parts[1].parse::<f64>(), parts[2].parse::<f64>()) {
                                    let driver = if parts.len() > 3 { parse_bool_fuzzy(parts[3]) } else { false };
                                    _players.push(PlayerPoint { x, z, name: name.clone(), id: rid.clone(), driver, label: name });
                                }
                            }
                        }
                    }
                } else if let Some(p_map) = players_val.as_mapping() {
                    for (key, val) in p_map {
                        let name = match key.as_str() { Some(s) => s.to_string(), None => "Unknown".into() };
                        if let Some(s_str) = val.get("section").and_then(|v| v.as_str()) {
                            if let Some((x, z)) = parse_coords_f64(s_str) {
                                let driver = val.get("driver").and_then(|v| {
                                    if let Some(b) = v.as_bool() { Some(b) }
                                    else if let Some(s) = v.as_str() { Some(parse_bool_fuzzy(s)) }
                                    else { None }
                                }).unwrap_or(false);
                                _players.push(PlayerPoint { x, z, name: name.clone(), id: rid.clone(), driver, label: name });
                            }
                        }
                    }
                }
            }
        }
    }

    if _sections.is_empty() { return Err("No sections found".into()); }

    let mut min_x = i32::MAX; let mut max_x = i32::MIN;
    let mut min_z = i32::MAX; let mut max_z = i32::MIN;

    for s in &_sections { if s.x < min_x { min_x = s.x; } if s.x > max_x { max_x = s.x; } if s.z < min_z { min_z = s.z; } if s.z > max_z { max_z = s.z; } }
    for p in &_players { let px = p.x as i32; let pz = p.z as i32; if px < min_x { min_x = px; } if px > max_x { max_x = px; } if pz < min_z { min_z = pz; } if pz > max_z { max_z = pz; } }
    min_x -= 3; max_x += 3; min_z -= 3; max_z += 3;

    let raw_w = (max_x - min_x + 1) as usize;
    let raw_h = (max_z - min_z + 1) as usize;
    let scale_factor = if raw_w > 8192 || raw_h > 8192 { ((raw_w.max(raw_h) as f64) / 8192.0).ceil() as i32 } else { 1 };

    let width = (raw_w as f64 / scale_factor as f64).ceil() as usize;
    let height = (raw_h as f64 / scale_factor as f64).ceil() as usize;

    let mut grid = vec![vec![f64::NAN; width]; height];
    let mut hover = vec![vec![String::new(); width]; height];

    // Собираем все уникальные хеши для палитры
    let mut used_colors = std::collections::HashSet::new();

    for s in &_sections {
        // HASH COLOR: Зависит только от имени ID
        let color_idx = calculate_color_idx(&s.id);
        used_colors.insert(color_idx);

        let c = ((s.x - min_x) / scale_factor) as usize;
        let r = ((s.z - min_z) / scale_factor) as usize;
        if r < height && c < width {
            grid[r][c] = color_idx as f64;
            hover[r][c] = format!("Регион: {} (X:{}, Z:{})", s.id, s.x, s.z);
        }
    }

    // Палитра до 1002 цветов (хэш по модулю 1000 + резерв)
    let max_idx = 1002;
    let mut colorscale = vec![(0.0, "rgba(0,0,0,0)".into())];
    let step = 1.0 / (max_idx as f64);

    // Для 0-го индекса прозрачность
    colorscale.push((step * 0.5, "rgba(0,0,0,0)".into()));

    for i in 1..max_idx {
        // Генерируем цвет на основе индекса (он же хэш)
        // Это детерминированный хаос
        let hue = (i as f64 * 137.508 * 5.0) % 360.0; // *5 для большего разброса

        // Избегаем оранжевого (20-50), сдвигаем в синий
        let final_hue = if hue > 25.0 && hue < 55.0 { (hue + 180.0) % 360.0 } else { hue };

        // Разная яркость для соседних индексов
        let light = 40 + (i % 30);

        let color = format!("hsl({:.1}, 75%, {}%)", final_hue, light);

        let start = (i as f64) / (max_idx as f64);
        let end = (i as f64 + 1.0) / (max_idx as f64);
        colorscale.push((start, color.clone()));
        colorscale.push((end, color));
    }

    let df = _sections.to_dataframe()?;
    let grouped = df.lazy().group_by(["id"]).agg([col("x").mean(), col("z").mean()]).collect()?;
    let c_ids = grouped.column("id")?.str()?;
    let c_xs = grouped.column("x")?.f64()?;
    let c_zs = grouped.column("z")?.f64()?;
    let mut centers = Vec::new();
    for i in 0..c_ids.len() {
        if let (Some(id), Some(x), Some(z)) = (c_ids.get(i), c_xs.get(i), c_zs.get(i)) {
            centers.push(RegionCenter{id:id.into(), x, z});
        }
    }

    let x_axis = (0..width).map(|i| min_x + (i as i32 * scale_factor)).collect();
    let z_axis = (0..height).map(|i| min_z + (i as i32 * scale_factor)).collect();

    Ok(ProcessedRegionsData {
        players_df: _players,
        region_centers_df: centers,
        heatmap_data: RegionsHeatmap {
            x_axis, z_axis,
            heatmap_grid: grid,
            hovertext_grid: hover,
            colorscale,
            zmax: max_idx as f64 // Важно для мэппинга хэшей
        },
        bounds: DataBounds { min_x, max_x, min_z, max_z }
    })
}

fn process_heatmap_data_rust(
    players: &Vec<PlayerPoint>, min_x: i32, max_x: i32, min_z: i32, max_z: i32, cell_size: u32
) -> Result<ProcessedHeatmapData, Box<dyn Error + Send + Sync>> {
    if players.is_empty() { return Ok(ProcessedHeatmapData::default()); }
    let df = players.to_dataframe()?;
    let cs = lit(cell_size as i32);
    let grouped = df.lazy()
        .with_column((col("x").floor_div(cs.clone()) * cs.clone()).alias("cx"))
        .with_column((col("z").floor_div(cs.clone()) * cs).alias("cz"))
        .group_by(["cx", "cz"])
        .agg([col("name").count().alias("cnt"), col("name").implode().alias("names")])
        .collect()?;

    let w = ((max_x - min_x) as f64 / cell_size as f64).ceil() as usize + 1;
    let h = ((max_z - min_z) as f64 / cell_size as f64).ceil() as usize + 1;
    if w > 8192 || h > 8192 { return Ok(ProcessedHeatmapData::default()); }

    let mut grid = vec![vec![f64::NAN; w]; h];
    let mut hover = vec![vec!["".into(); w]; h];
    let cxs = grouped.column("cx")?.f64()?;
    let czs = grouped.column("cz")?.f64()?;
    let cnts = grouped.column("cnt")?.u32()?;
    let names = grouped.column("names")?;
    let mut max_val = 1.0;

    for i in 0..cxs.len() {
        if let (Some(cx), Some(cz), Some(cnt)) = (cxs.get(i), czs.get(i), cnts.get(i)) {
            let c = ((cx as i32 - min_x) / cell_size as i32) as usize;
            let r = ((cz as i32 - min_z) / cell_size as i32) as usize;
            if r < h && c < w {
                grid[r][c] = cnt as f64;
                if cnt as f64 > max_val { max_val = cnt as f64; }
                let n_list = match names.get(i) {
                    Ok(AnyValue::List(s)) => s.iter().filter_map(|v| match v {
                        AnyValue::String(s) => Some(s.to_string()),
                        AnyValue::StringOwned(s) => Some(s.to_string()),
                        _ => None
                    }).collect::<Vec<_>>().join(", "),
                    _ => "".into()
                };
                hover[r][c] = format!("N: {}<br>{}", cnt, n_list);
            }
        }
    }
    let x_axis = (0..w).map(|i| min_x + (i as i32 * cell_size as i32)).collect();
    let z_axis = (0..h).map(|i| min_z + (i as i32 * cell_size as i32)).collect();
    let colors = vec![(0.0, "rgba(0,0,0,0)".into()), (0.2, "#ffffb2".into()), (1.0, "#bd0026".into())];
    Ok(ProcessedHeatmapData { x_axis, z_axis, heatmap_grid: grid, hovertext_grid: hover, colorscale: colors, zmax: max_val })
}