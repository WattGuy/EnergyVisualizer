use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use polars::prelude::*;
use serde_yaml::Value as YamlValue;

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ProcessedData {
    pub regions_data: Option<ProcessedRegionsData>,
    pub heatmap_data: Option<ProcessedHeatmapData>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DataBounds {
    pub min_x: i32, pub max_x: i32,
    pub min_z: i32, pub max_z: i32,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProcessedRegionsData {
    pub players_df: Vec<PlayerPoint>,
    pub region_centers_df: Vec<RegionCenter>,
    pub heatmap_data: RegionsHeatmap,
    pub bounds: DataBounds,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ProcessedHeatmapData {
    pub x_axis: Vec<i32>, pub z_axis: Vec<i32>,
    pub heatmap_grid: Vec<Vec<f64>>,
    pub hovertext_grid: Vec<Vec<String>>,
    pub colorscale: Vec<(f64, String)>,
    pub zmax: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct RegionsHeatmap {
    pub x_axis: Vec<i32>, pub z_axis: Vec<i32>,
    // Используем f64, чтобы можно было писать NAN (пустоту)
    pub heatmap_grid: Vec<Vec<f64>>,
    // Текстовая сетка для ховера
    pub hovertext_grid: Vec<Vec<String>>,
    pub colorscale: Vec<(f64, String)>,
    pub zmax: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SectionPoint {
    pub x: i32, pub z: i32, pub id: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PlayerPoint {
    pub x: f64, pub z: f64,
    pub name: String, pub id: String,
    pub driver: bool, pub label: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RegionCenter {
    pub id: String, pub x: f64, pub z: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppData {
    pub regions: Option<HashMap<String, RegionData>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RegionData {
    pub sections: Option<Vec<String>>,
    #[serde(default)]
    pub players: YamlValue,
}

pub trait ToDataFrameVec {
    fn to_dataframe(&self) -> Result<DataFrame, PolarsError>;
}

impl ToDataFrameVec for Vec<PlayerPoint> {
    fn to_dataframe(&self) -> Result<DataFrame, PolarsError> {
        let names: Vec<String> = self.iter().map(|p| p.name.clone()).collect();
        let xs: Vec<f64> = self.iter().map(|p| p.x).collect();
        let zs: Vec<f64> = self.iter().map(|p| p.z).collect();
        df!("name" => names, "x" => xs, "z" => zs)
    }
}

impl ToDataFrameVec for Vec<SectionPoint> {
    fn to_dataframe(&self) -> Result<DataFrame, PolarsError> {
        let ids: Vec<String> = self.iter().map(|p| p.id.clone()).collect();
        let xs: Vec<i32> = self.iter().map(|p| p.x).collect();
        let zs: Vec<i32> = self.iter().map(|p| p.z).collect();
        let xs_f64: Vec<f64> = xs.iter().map(|&v| v as f64).collect();
        let zs_f64: Vec<f64> = zs.iter().map(|&v| v as f64).collect();
        df!("id" => ids, "x" => xs_f64, "z" => zs_f64, "x_int" => xs, "z_int" => zs)
    }
}