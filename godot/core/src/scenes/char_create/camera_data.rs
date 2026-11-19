//! Camera columns from the same Retail and Skyborne DB2 exports as the creation roster.

use std::{collections::HashMap, path::Path};

use glam::Vec3;

use crate::{
    asset_product::AssetProduct,
    csv_util::read_db2_rows,
    player_model_data::{FOREVER_DB2_DIR, RETAIL_DB2_DIR},
};

#[derive(Clone, Copy, Debug, Default)]
pub struct CategoryCamera {
    /// Fraction along the full-body to close-up path; Retail exposes zoom as 0–100.
    pub zoom: f32,
    pub distance_offset: f32,
}

pub struct CreationCameraCatalog {
    retail: CameraRows,
    forever: CameraRows,
}

impl CreationCameraCatalog {
    pub fn load(data_root: &Path) -> Result<Self, String> {
        Ok(Self {
            retail: CameraRows::load(&data_root.join(RETAIL_DB2_DIR))?,
            forever: CameraRows::load(&data_root.join(FOREVER_DB2_DIR))?,
        })
    }

    pub fn lookup(
        &self,
        product: AssetProduct,
        model: u32,
        category: Option<u32>,
    ) -> Result<(Vec3, CategoryCamera), String> {
        let rows = match product {
            AssetProduct::Retail => &self.retail,
            AssetProduct::Forever => &self.forever,
        };
        let face = *rows
            .face_offsets
            .get(&model)
            .ok_or_else(|| format!("missing {product:?} ChrModel camera row {model}"))?;
        let category = match category {
            Some(id) => *rows.categories.get(&id).ok_or_else(|| {
                format!("missing {product:?} ChrCustomizationCategory camera row {id}")
            })?,
            None => CategoryCamera::default(), // Outside Customize: Retail requests zoom 0.
        };
        Ok((face, category))
    }
}

struct CameraRows {
    categories: HashMap<u32, CategoryCamera>,
    face_offsets: HashMap<u32, Vec3>,
}

impl CameraRows {
    fn load(dir: &Path) -> Result<Self, String> {
        let mut categories = HashMap::new();
        read_db2_rows(&dir.join("ChrCustomizationCategory.csv"), |row| {
            let zoom: i32 = row.parse("CameraZoomLevel")?;
            categories.insert(
                row.parse("ID")?,
                CategoryCamera {
                    zoom: zoom.clamp(0, 100) as f32 / 100.0,
                    distance_offset: row.parse("CameraDistanceOffset")?,
                },
            );
            Ok(())
        })?;
        let mut face_offsets = HashMap::new();
        read_db2_rows(&dir.join("ChrModel.csv"), |row| {
            let offset = Vec3::new(
                row.parse("FaceCustomizationOffset_0")?,
                row.parse("FaceCustomizationOffset_1")?,
                row.parse("FaceCustomizationOffset_2")?,
            );
            face_offsets.insert(row.parse("ID")?, offset);
            Ok(())
        })?;
        Ok(Self {
            categories,
            face_offsets,
        })
    }
}
