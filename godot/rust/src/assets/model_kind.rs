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
    fn resolves_real_authored_model_kinds_and_validates_headers() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let resolver = super::super::creature::local_resolver(&data);
        for (fdid, expected, wrong) in [
            (106869, ModelKind::Wmo, ModelKind::M2),
            (4928485, ModelKind::Wmo, ModelKind::M2),
            (199999, ModelKind::M2, ModelKind::Wmo),
        ] {
            let kind = resolve_model_kind(&data, AssetProduct::Retail, fdid, &resolver).unwrap();
            assert_eq!(kind, expected);
            let path = data.join(format!("models/{fdid}.{}", kind.extension()));
            let bytes = std::fs::read(path).unwrap();
            assert!(kind.validate_header(fdid, &bytes).is_ok());
            assert!(wrong.validate_header(fdid, &bytes).is_err());
        }
    }

    #[test]
    fn resolves_product_qualified_kind_and_rejects_conflicting_receipts() {
        use game_engine_core::model_asset_index::{ModelAssetIndex, ModelAssetReceipt};
        use osso_asset_resolver::AssetResolverConfig;
        let data = std::env::temp_dir().join(format!("model-kind-conflict-{}", std::process::id()));
        std::fs::create_dir_all(data.join("cache")).unwrap();
        std::fs::write(
            data.join("community-listfile.csv"),
            concat!(
                "106869;world/wmo/azeroth/buildings/guardtower/guardtower.wmo\n",
                "4928485;world/wmo/expansion10/arathor/11at_arathor_airship01.wmo\n",
            ),
        )
        .unwrap();
        let key = "0123456789abcdef0123456789abcdef";
        let mut index = ModelAssetIndex::default();
        for (product, fdid, kind) in [
            (AssetProduct::Retail, 106869, "m2"),
            (AssetProduct::Forever, 106869, "wmo"),
            (AssetProduct::Retail, 4928485, "m2"),
            (AssetProduct::Retail, 4928485, "wmo"),
        ] {
            index
                .insert(ModelAssetReceipt {
                    product,
                    fdid,
                    kind: kind.to_owned(),
                    build_key: key.to_owned(),
                    build: "fixture".to_owned(),
                    path: format!("products/{}/{key}/models/{fdid}.{kind}", product.as_str()),
                    bytes: 1,
                    sha256: "a".repeat(64),
                    content_key: "b".repeat(32),
                })
                .unwrap();
        }
        std::fs::write(
            data.join("cache/model-asset-index.json"),
            index.to_json().unwrap(),
        )
        .unwrap();
        let resolver = CascListfileResolver::new(
            AssetResolverConfig::new()
                .with_data_root(&data)
                .with_shared_data_root(&data)
                .with_cache_root(data.join("cache")),
        );
        let error = resolve_model_kind(&data, AssetProduct::Retail, 106869, &resolver).unwrap_err();
        assert!(error.contains("disagrees with listfile"), "{error}");
        assert_eq!(
            resolve_model_kind(&data, AssetProduct::Forever, 106869, &resolver).unwrap(),
            ModelKind::Wmo
        );
        let error =
            resolve_model_kind(&data, AssetProduct::Retail, 4928485, &resolver).unwrap_err();
        assert!(error.contains("ambiguous model-kind receipts"), "{error}");
        std::fs::remove_dir_all(data).unwrap();
    }
}
