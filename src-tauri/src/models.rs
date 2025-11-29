use df_derive::ToDataFrame;
use serde::{ Deserialize, Serialize };

pub mod dataframe {
    use polars::prelude::{ DataFrame, DataType, PolarsResult };

    pub trait ToDataFrame {
        fn to_dataframe(&self) -> PolarsResult<DataFrame>;
        fn empty_dataframe() -> PolarsResult<DataFrame>;
        fn schema() -> PolarsResult<Vec<(&'static str, DataType)>>;
    }

    pub trait Columnar: Sized {
        fn columnar_to_dataframe(items: &[Self]) -> PolarsResult<DataFrame>;
    }

    pub trait ToDataFrameVec {
        fn to_dataframe(&self) -> PolarsResult<DataFrame>;
    }

    impl<T> ToDataFrameVec for [T] where T: Columnar + ToDataFrame {
        fn to_dataframe(&self) -> PolarsResult<DataFrame> {
            if self.is_empty() {
                return <T as ToDataFrame>::empty_dataframe();
            }
            <T as Columnar>::columnar_to_dataframe(self)
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppData {
    pub regions: std::collections::HashMap<String, RegionData>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RegionData {
    pub sections: Option<Vec<String>>,
    pub players: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToDataFrame)]
#[df_derive(trait = "crate::dataframe::ToDataFrame")]
pub struct SectionPoint {
    pub x: i32,
    pub z: i32,
    pub id: String,
    pub p_type: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToDataFrame)]
#[df_derive(trait = "crate::dataframe::ToDataFrame")]
pub struct PlayerPoint {
    pub x: i32,
    pub z: i32,
    pub id: String,
    pub p_type: String, 
    pub label: String,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ProcessedData {
    pub regions_data: Option<ProcessedRegionsData>,
    pub heatmap_data: Option<ProcessedHeatmapData>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ProcessedRegionsData {
    pub players_df: Vec<PlayerPoint>,
    pub sections_df: Vec<SectionPoint>,
    pub region_centers_df: Vec<RegionCenter>,
    pub heatmap_data: RegionsHeatmap,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, ToDataFrame)]
#[df_derive(trait = "crate::dataframe::ToDataFrame")]
pub struct RegionCenter {
    pub id: String,
    pub x: f64,
    pub z: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct RegionsHeatmap {
    pub x_axis: Vec<i32>,
    pub z_axis: Vec<i32>,
    pub heatmap_grid: Vec<Vec<i32>>,
    pub colorscale: Vec<(f64, String)>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ProcessedHeatmapData {
    pub x_axis: Vec<i32>,
    pub z_axis: Vec<i32>,
    pub heatmap_grid: Vec<Vec<f64>>,
    pub hovertext_grid: Vec<Vec<String>>,
    pub colorscale: Vec<(f64, String)>,
    pub zmax: f64,
}
