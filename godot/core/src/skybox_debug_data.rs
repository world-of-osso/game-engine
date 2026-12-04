//! Skybox debug uses the active DB2 CSV exports, not uncensused raw sections.
use std::path::Path;

use crate::csv_util::read_db2_rows;
use crate::light_lookup_types::{LightParamsFlags, LightSkyboxFlags};

pub fn read_light_skybox(data_root: &Path, id: u32) -> Result<(u32, LightSkyboxFlags), String> {
    let (fdid, flags) = read_sky_row(data_root, "LightSkybox.csv", id, "SkyboxFileDataID")?;
    if fdid == 0 {
        return Err(format!("LightSkybox {id} has no authored model FileDataID"));
    }
    Ok((fdid, LightSkyboxFlags::from_bits(flags)))
}

pub fn read_light_params_skybox(
    data_root: &Path,
    id: u32,
) -> Result<(u32, LightParamsFlags), String> {
    let (skybox_id, flags) = read_sky_row(data_root, "LightParams.csv", id, "LightSkyboxID")?;
    Ok((skybox_id, LightParamsFlags::from_bits(flags)))
}

fn read_sky_row(root: &Path, file: &str, id: u32, column: &str) -> Result<(u32, u32), String> {
    let path = root.join("db2/active").join(file);
    let mut result = None;
    read_db2_rows(&path, |row| {
        if result.is_none() && row.parse::<u32>("ID")? == id {
            result = Some((row.parse(column)?, row.parse("Flags")?));
        }
        Ok(())
    })?;
    result.ok_or_else(|| format!("{}: row {id} is absent", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_authored_skybox_and_light_params_keep_original_ids_and_flags() {
        let root = Path::new("data");
        let (fdid, flags) = read_light_skybox(root, 653).unwrap();
        assert_eq!(fdid, 5_412_968);
        assert_eq!(flags.bits(), 0b01111);
        let (skybox_id, flags) = read_light_params_skybox(root, 5615).unwrap();
        assert_eq!(skybox_id, 653);
        assert_eq!(flags.bits(), 0);
    }

    #[test]
    fn unknown_skybox_id_is_an_explicit_error_not_another_model() {
        let error = read_light_skybox(Path::new("data"), u32::MAX).unwrap_err();
        assert_eq!(
            error,
            "data/db2/active/LightSkybox.csv: row 4294967295 is absent"
        );
    }
}
