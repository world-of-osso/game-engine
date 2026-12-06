//! Shared kind selection for numeric authored model references.
use std::path::Path;

use game_engine_core::asset_product::AssetProduct;
use osso_asset_resolver::CascListfileResolver;

use super::creature::load_asset_index;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelKind {
    M2,
    Wmo,
}

impl ModelKind {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::M2 => "m2",
            Self::Wmo => "wmo",
        }
    }

    fn from_path(path: &str) -> Option<Self> {
        match Path::new(path).extension()?.to_str()? {
            "m2" => Some(Self::M2),
            "wmo" => Some(Self::Wmo),
            _ => None,
        }
    }

    pub(crate) fn validate_header(self, fdid: u32, bytes: &[u8]) -> Result<(), String> {
        let valid = match self {
            Self::M2 => bytes.starts_with(b"MD20") || bytes.starts_with(b"MD21"),
            Self::Wmo => bytes.starts_with(b"REVM") && bytes.get(12..16) == Some(b"DHOM"),
        };
        if !valid {
            return Err(format!(
                "FDID {fdid}: selected {} receipt/path disagrees with model header",
                self.extension()
            ));
        }
        Ok(())
    }
}

pub(crate) fn resolve_model_kind(
    data_root: &Path,
    product: AssetProduct,
    fdid: u32,
    resolver: &CascListfileResolver,
) -> Result<ModelKind, String> {
    let path = resolver.resolve_path(fdid);
    let listed = path.as_deref().and_then(ModelKind::from_path);
    if data_root.join("cache/model-asset-index.json").is_file() {
        let index = load_asset_index(data_root)?;
        let m2 = index.receipt(product, fdid, "m2").is_ok();
        let wmo = index.receipt(product, fdid, "wmo").is_ok();
        match (m2, wmo) {
            (true, true) => {
                return Err(format!(
                    "{} FDID {fdid}: ambiguous model-kind receipts",
                    product.as_str()
                ));
            }
            (true, false) => return require_kind(product, fdid, listed, ModelKind::M2),
            (false, true) => return require_kind(product, fdid, listed, ModelKind::Wmo),
            (false, false) => {}
        }
    }
    listed.ok_or_else(|| {
        format!(
            "{} FDID {fdid}: unresolved model kind for {path:?}",
            product.as_str()
        )
    })
}

fn require_kind(
    product: AssetProduct,
    fdid: u32,
    listed: Option<ModelKind>,
    receipt: ModelKind,
) -> Result<ModelKind, String> {
    if listed.is_some_and(|kind| kind != receipt) {
        return Err(format!(
            "{} FDID {fdid}: model receipt kind {receipt:?} disagrees with listfile {listed:?}",
            product.as_str()
        ));
    }
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_real_authored_model_formats_without_parser_fallback() {
        assert_eq!(
            ModelKind::from_path("world/wmo/azeroth/buildings/guardtower/guardtower.wmo"),
            Some(ModelKind::Wmo)
        );
        assert_eq!(
            ModelKind::from_path("world/wmo/expansion10/arathor/11at_arathor_airship01.wmo"),
            Some(ModelKind::Wmo)
        );
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/models");
        let wmo = std::fs::read(data.join("106869.wmo")).unwrap();
        let spell_wmo = std::fs::read(data.join("4928485.wmo")).unwrap();
        let m2 = std::fs::read(data.join("199999.m2")).unwrap();
        assert!(ModelKind::Wmo.validate_header(106869, &wmo).is_ok());
        assert!(ModelKind::Wmo.validate_header(4928485, &spell_wmo).is_ok());
        assert!(ModelKind::M2.validate_header(106869, &wmo).is_err());
        assert!(ModelKind::M2.validate_header(199999, &m2).is_ok());
        assert!(ModelKind::Wmo.validate_header(199999, &m2).is_err());
        assert!(
            require_kind(
                AssetProduct::Retail,
                106869,
                Some(ModelKind::Wmo),
                ModelKind::M2
            )
            .is_err()
        );
    }
}
