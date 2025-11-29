#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;

mod models;

use models::*;
use std::collections::HashMap;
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

use crate::models::dataframe::ToDataFrameVec;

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
        .setup(|app| {
            // Опционально: автоматическое открытие DevTools в debug-режиме
            #[cfg(debug_assertions)]
            {
                if let Some(_window) = app.get_window("main") {
                    // Ошибка была здесь. Закомментировано для исправления сборки.
                    // Если вам нужны devtools, используйте правую кнопку мыши в приложении -> Inspect
                    // _window.open_devtools();
                }
            }
            Ok(())
        })
        // Здесь регистрируйте ваши команды
        // .invoke_handler(tauri::generate_handler![process_regions_data_rust_wrapper])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}


#[tauri::command]
fn get_initial_config() -> (String, String) {
    let app_info = AppInfo { name: APP_NAME, author: APP_AUTHOR };
    let config_dir = app_root(AppDataType::UserConfig, &app_info).unwrap_or_else(|_|
        PathBuf::from(".")
    );
    let app_dir = app_root(AppDataType::UserConfig, &app_info).unwrap_or_else(|_|
        PathBuf::from(".")
    );

    std::fs::create_dir_all(&config_dir).ok();

    let screen_file = init_resource(&config_dir, DEFAULT_SCREEN_NAME, "screen.yml");
    let map_file = init_resource(&config_dir, DEFAULT_MAP_NAME, "map.png");

    (screen_file.to_string_lossy().to_string(), map_file.to_string_lossy().to_string())
}

#[tauri::command]
async fn save_file_async(configDir: String, contentsBase64: String) -> Result<String, String> {
    let save_path = Path::new(&configDir).join(DEFAULT_SCREEN_NAME);
    let bytes = BASE64_STANDARD.decode(&contentsBase64).map_err(|e| e.to_string())?;
    let yaml_content = String::from_utf8(bytes).map_err(|e| e.to_string())?;

    std::fs::write(&save_path, yaml_content).map_err(|e| e.to_string())?;
    Ok(save_path.to_string_lossy().to_string())
}

#[tauri::command]
async fn load_map_as_base64_async(
    state: tauri::State<'_, Arc<RwLock<AppState>>>,
    map_path: String
) -> Result<MapData, String> {
    let result = load_map_data_internal(&map_path).unwrap_or_else(|e| MapData {
        encoded_image: None,
        map_error: Some(e.to_string()),
    });

    println!("{:?}", result.map_error);

    let mut app_state = state.write().await;
    app_state.map_data = result.clone();

    Ok(result)
}

#[tauri::command]
async fn load_and_process_data_async(
    state: tauri::State<'_, Arc<RwLock<AppState>>>,
    screenFile: String,
    cellSize: u32,
    mapXMin: i32,
    mapXMax: i32,
    mapZMin: i32,
    mapZMax: i32
) -> Result<ProcessedData, String> {
    let processing_task = tokio::task::spawn_blocking(move || {
        let yaml_content = std::fs::read_to_string(&screenFile)?;
        let data: AppData = serde_yaml::from_str(&yaml_content)?;

        let regions_data = process_regions_data_rust(&data)?;
        let heatmap_data = process_heatmap_data_rust(
            &data,
            mapXMin,
            mapXMax,
            mapZMin,
            mapZMax,
            cellSize
        )?;

        let result = ProcessedData {
            regions_data: Some(regions_data),
            heatmap_data: Some(heatmap_data),
            error: None,
        };

        Ok(result) as Result<ProcessedData, Box<dyn std::error::Error + Send + Sync>>
    });

    let result = match processing_task.await {
        Ok(Ok(data)) => {
            data
        }

        Ok(Err(e)) => {
            let err_msg = format!("Ошибка при обработке данных: {}", e);
            println!("[Processor] {}", err_msg);
            ProcessedData { error: Some(err_msg), ..Default::default() }
        }

        Err(e) => {
            let err_msg = format!("Ошибка потока обработки: {}", e);
            println!("[Processor] {}", err_msg);
            ProcessedData { error: Some(err_msg), ..Default::default() }
        }
    };

    let mut app_state = state.write().await;
    app_state.processed_data = result.clone();

    Ok(result)
}


fn init_resource(config_dir: &Path, def_name: &str, def_path: &str) -> PathBuf {
    let res = config_dir.join(def_name);
    if res.exists() {
        res
    } else {
        PathBuf::from(def_path)
    }
}

fn load_map_data_internal(map_path: &str) -> Result<MapData, String> {
    let mut file = File::open(map_path).map_err(|e|
        format!("!!! ОШИБКА Карты: Файл '{}' не найден. {}", map_path, e)
    )?;

    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer).map_err(|e| e.to_string())?;

    let encoded_image = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(&buffer));

    Ok(MapData {
        encoded_image: Some(encoded_image),
        map_error: None,
    })
}


fn parse_coords(coord_str: &str) -> Result<(i32, i32), Box<dyn Error + Send + Sync>> {
    let parts: Vec<&str> = coord_str.split(',').collect();
    if parts.len() != 2 {
        return Err(format!("Неверный формат координат: {}", coord_str).into());
    }
    let x = parts[0].trim().parse::<i32>()?;
    let z = parts[1].trim().parse::<i32>()?;
    Ok((x, z))
}

fn parse_player(
    player_str: &str,
    region_id: &str
) -> Result<PlayerPoint, Box<dyn Error + Send + Sync>> {
    let parts: Vec<&str> = player_str.splitn(2, ',').collect();
    if parts.len() < 2 {
        return Err(format!("Неверный формат игрока: {}", player_str).into());
    }

    let name = parts[0].trim().to_string();
    let coords_str = parts[1].trim();

    let coords_only = coords_str.trim_start_matches('[').trim_end_matches(']');

    let (x, z) = parse_coords(coords_only)?;

    Ok(PlayerPoint {
        x,
        z,
        id: region_id.to_string(),
        p_type: "Player".to_string(),
        label: name.clone(),
        name: name,
    })
}

fn process_regions_data_rust(
    data: &AppData
) -> Result<ProcessedRegionsData, Box<dyn Error + Send + Sync>> {
    let mut _sections: Vec<SectionPoint> = Vec::new();
    let mut _players: Vec<PlayerPoint> = Vec::new();

    // 1. Парсинг данных
    for (_region_id, _region_data) in &data.regions {
        let region_id_str = _region_id.to_string();

        if let Some(sections_vec) = &_region_data.sections {
            for section_str in sections_vec {
                match parse_coords(section_str) {
                    Ok((x, z)) => {
                        _sections.push(SectionPoint {
                            x,
                            z,
                            id: region_id_str.clone(),
                            p_type: "Section".to_string(),
                            label: format!("[{}, {}]<br>{}", x, z, region_id_str),
                        });
                    }
                    Err(e) => {
                        println!(
                            "    [Регион {}]: Ошибка парсинга секции: {} | {}",
                            region_id_str, section_str, e
                        );
                    }
                }
            }
        }

        if let Some(players_vec) = &_region_data.players {
            for player_str in players_vec {
                match parse_player(player_str, &region_id_str) {
                    Ok(player_point) => {
                        _players.push(player_point);
                    }
                    Err(e) => {
                        println!(
                            "    [Регион {}]: Ошибка парсинга игрока: {} | {}",
                            region_id_str, player_str, e
                        );
                    }
                }
            }
        }
    }

    if _sections.is_empty() {
        return Err(Box::new(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Нет данных секций для построения карты.",
        )));
    }

    // 2. Обработка через Polars
    let sections_df = _sections.to_dataframe()?;

    let region_centers_lf = sections_df
        .clone()
        .lazy()
        .group_by(["id"])
        .agg([col("x").mean().alias("x"), col("z").mean().alias("z")]);

    let region_centers_df = region_centers_lf.collect()?;

    let ids: &ChunkedArray<StringType> = region_centers_df.column("id")?.str()?;
    let xs: &ChunkedArray<Float64Type> = region_centers_df.column("x")?.f64()?;
    let zs: &ChunkedArray<Float64Type> = region_centers_df.column("z")?.f64()?;

    let region_centers: Vec<RegionCenter> = ids
        .into_iter()
        .zip(xs.into_iter())
        .zip(zs.into_iter())
        .filter_map(|((id_opt, x_opt), z_opt)| match (id_opt, x_opt, z_opt) {
            (Some(id), Some(x), Some(z)) => Some(RegionCenter {
                id: id.to_string(),
                x,
                z,
            }),
            _ => None,
        })
        .collect();

    let ranges_df = sections_df
        .clone()
        .lazy()
        .select([
            col("x").min().alias("min_x"),
            col("x").max().alias("max_x"),
            col("z").min().alias("min_z"),
            col("z").max().alias("max_z"),
        ])
        .collect()?;

    let min_x: i32 = ranges_df.column("min_x")?.get(0)?.try_extract()?;
    let max_x: i32 = ranges_df.column("max_x")?.get(0)?.try_extract()?;
    let min_z: i32 = ranges_df.column("min_z")?.get(0)?.try_extract()?;
    let max_z: i32 = ranges_df.column("max_z")?.get(0)?.try_extract()?;

    // 3. Создание маппинга ID регионов
    let id_col = sections_df.column("id")?.str()?;
    let mut region_to_int_id: HashMap<String, i32> = HashMap::new();
    let mut current_id = 1;

    for id_opt in id_col.into_iter() {
        if let Some(id_str) = id_opt {
            region_to_int_id
                .entry(id_str.to_string())
                .or_insert_with(|| {
                    let old_id = current_id;
                    current_id += 1;
                    old_id
                });
        }
    }
    let n_regions = region_to_int_id.len();

    // 4. Подготовка сетки (ИСПРАВЛЕННАЯ ЧАСТЬ)
    let x_axis: Vec<i32> = (min_x..=max_x).collect();
    let z_axis: Vec<i32> = (min_z..=max_z).collect();

    // Создаем саму сетку (заполняем нулями)
    let mut heatmap_grid: Vec<Vec<i32>> = vec![vec![0; x_axis.len()]; z_axis.len()];

    // Создаем карты поиска индекса по координате (HashMap<Coordinate, Index>)
    let x_map: HashMap<i32, usize> = x_axis
        .iter()
        .enumerate()
        .map(|(i, &val)| (val, i))
        .collect();

    let z_map: HashMap<i32, usize> = z_axis
        .iter()
        .enumerate()
        .map(|(i, &val)| (val, i))
        .collect();

    let x_col = sections_df.column("x")?.i32()?;
    let z_col = sections_df.column("z")?.i32()?;

    // 5. Заполнение сетки
    for ((x_opt, z_opt), id_opt) in x_col
        .into_iter()
        .zip(z_col.into_iter())
        .zip(id_col.into_iter())
    {
        if let (Some(x), Some(z), Some(id)) = (x_opt, z_opt, id_opt) {
            if let (Some(&z_idx), Some(&x_idx), Some(&region_int_id)) = (
                z_map.get(&z),            // Теперь z_map существует
                x_map.get(&x),            // Теперь x_map существует
                region_to_int_id.get(id),
            ) {
                heatmap_grid[z_idx][x_idx] = region_int_id; // Теперь heatmap_grid существует
            }
        }
    }

    // 6. Генерация цветов
    let palette = vec![
        "#636EFA", "#EF553B", "#00CC96", "#AB63FA", "#FFA15A",
        "#19D3F3", "#FF6692", "#B6E880", "#FF97FF", "#FECB52",
    ];

    let mut colorscale: Vec<(f64, String)> = Vec::new();
    colorscale.push((0.0, "rgba(0, 0, 0, 0)".to_string()));

    let n_f64 = n_regions as f64;

    for (i, region_int_id) in (1..=n_regions).enumerate() {
        let color_str = palette[i % palette.len()].to_string();
        let id_f64 = region_int_id as f64;

        // Нормализация значений для шкалы plotly (0..1)
        let val_start = (id_f64 - 0.5) / (n_f64 + 1.0);
        let val_end = (id_f64 + 0.5) / (n_f64 + 1.0);

        if i == 0 {
            colorscale.push((0.0000001, color_str.clone()));
        }
        colorscale.push((val_start, color_str.clone()));
        colorscale.push((val_end, color_str));
    }

    let heatmap_data = RegionsHeatmap {
        x_axis,
        z_axis,
        heatmap_grid,
        colorscale,
    };

    Ok(ProcessedRegionsData {
        players_df: _players,
        sections_df: _sections,
        region_centers_df: region_centers,
        heatmap_data,
    })
}

fn process_heatmap_data_rust(
    data: &AppData,
    map_x_min: i32,
    map_x_max: i32,
    map_z_min: i32,
    map_z_max: i32,
    cell_size: u32
) -> Result<ProcessedHeatmapData, Box<dyn Error + Send + Sync>> {
    let mut players: Vec<PlayerPoint> = Vec::new();

    for (region_id, region_data) in &data.regions {
        if let Some(players_vec) = &region_data.players {
            for player_str in players_vec {
                if let Ok(player_point) = parse_player(player_str, region_id) {
                    players.push(player_point);
                } else {
                    println!("    [Регион {}]: Ошибка парсинга игрока: {}", region_id, player_str);
                }
            }
        }
    }

    if players.is_empty() {
        return Ok(ProcessedHeatmapData::default());
    }

    let df = players.to_dataframe()?;

    std::print!("{}", df.to_string() + "\n");
    let cell_size_lit = lit(cell_size as i32);

    let df_cells_lf = df
        .lazy()
        .with_column(
            (col("x").floor_div(cell_size_lit.clone()) * cell_size_lit.clone())
                .alias("cell_x")
        )
        .with_column(
            (col("z").floor_div(cell_size_lit.clone()) * cell_size_lit)
                .alias("cell_z")
        );

    let df_cells = df_cells_lf.collect()?;

    let df_grouped = df_cells
        .lazy()
        .group_by(["cell_x", "cell_z"])
        .agg([col("name").implode().alias("names_list"), col("name").count().alias("count")])
        .collect()?;

    let x_axis: Vec<i32> = (map_x_min..=map_x_max).step_by(cell_size as usize).collect();
    let z_axis: Vec<i32> = (map_z_min..=map_z_max).step_by(cell_size as usize).collect();

    let grid_shape = (z_axis.len(), x_axis.len());

    let mut heatmap_grid: Vec<Vec<f64>> = vec![vec![f64::NAN; grid_shape.1]; grid_shape.0];
    let mut hovertext_grid: Vec<Vec<String>> =
        vec![vec![String::new(); grid_shape.1]; grid_shape.0];

    let x_map: HashMap<i32, usize> = x_axis
        .iter()
        .enumerate()
        .map(|(i, &x)| (x, i))
        .collect();
    let z_map: HashMap<i32, usize> = z_axis
        .iter()
        .enumerate()
        .map(|(i, &z)| (z, i))
        .collect();

    let cell_xs = df_grouped
        .column("cell_x")
        .unwrap()
        .i32()
        .expect("Column 'cell_x' not found or wrong type");
    let cell_zs = df_grouped
        .column("cell_z")
        .unwrap()
        .i32()
        .expect("Column 'cell_z' not found or wrong type");
    let counts = df_grouped
        .column("count")
        .unwrap()
        .u32()
        .expect("Column 'count' not found or wrong type");
    let names_list_series = df_grouped.column("names_list").expect("Column 'names_list' not found");

    let mut max_count = 1.0f64;

    for i in 0..df_grouped.height() {
        if let (Some(cell_x), Some(cell_z), Some(count)) =
            (cell_xs.get(i), cell_zs.get(i), counts.get(i))
        {
            if let (Some(&z_idx), Some(&x_idx)) = (z_map.get(&cell_z), x_map.get(&cell_x)) {

                let count_f64 = count as f64;
                max_count = max_count.max(count_f64);

                heatmap_grid[z_idx][x_idx] = count_f64;

                let names_av = names_list_series.get(i)?;

                let names_joined: String = match names_av {
                    AnyValue::List(series) => {
                        series.iter()
                            .filter_map(|av| {
                                match av {
                                    AnyValue::String(s_val) => Some(s_val.to_string()),
                                    AnyValue::StringOwned(s_val) => Some(s_val.to_string()),
                                    _ => None
                                }
                            })
                            .collect::<Vec<String>>()
                            .join(", ")
                    },
                    _ => String::new()
                };

                let hover_text = format!(
                    "<b>[{}, {}]</b> (-> [{}, {}])<br><b>Плотность: {}</b> игроков<br>{}",
                    cell_x, cell_z,
                    cell_x + (cell_size as i32) - 1,
                    cell_z + (cell_size as i32) - 1,
                    count,
                    names_joined
                );



                hovertext_grid[z_idx][x_idx] = hover_text;
            }
        }
    }

    let base_colorscale_rgb: Vec<String> = vec![
        "rgb(255,255,204)".to_string(),
        "rgb(255,237,160)".to_string(),
        "rgb(254,217,118)".to_string(),
        "rgb(254,178,76)".to_string(),
        "rgb(253,141,60)".to_string(),
        "rgb(252,78,42)".to_string(),
        "rgb(227,26,28)".to_string(),
        "rgb(189,0,38)".to_string(),
        "rgb(128,0,38)".to_string()
    ];

    let n_colors = base_colorscale_rgb.len() as f64;
    let base_colorscale_f: Vec<f64> = (0..base_colorscale_rgb.len())
        .map(|i| (i as f64) / (n_colors - 1.0))
        .collect();

    Ok(ProcessedHeatmapData {
        x_axis,
        z_axis,
        heatmap_grid,
        hovertext_grid,
        colorscale: combine_vectors(base_colorscale_f, base_colorscale_rgb),
        zmax: max_count,
    })
}

fn combine_vectors<F, S>(vec_f64: Vec<F>, vec_string: Vec<S>) -> Vec<(F, S)> {
    vec_f64
        .into_iter()
        .zip(vec_string)
        .collect()
}
