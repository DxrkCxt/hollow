// SPDX-License-Identifier: GPL-3.0-only

use hollow_protocol::KnownPack;
use hollow_protocol::registry::Version;

const CORE_NAMESPACE: &str = "minecraft";
const CORE_ID: &str = "core";

fn core_versions(version: Version) -> impl Iterator<Item = &'static str> {
    // Minor releases sharing a protocol number accept the same canonical core pack.
    let alias = match version {
        Version::V1_21 => Some("1.21.1"),
        Version::V1_21_7 => Some("1.21.8"),
        Version::V1_21_9 => Some("1.21.10"),
        Version::V26_1 => Some("26.1.1"),
        _ => None,
    };
    [Some(version.display_name()), alias].into_iter().flatten()
}

pub(super) fn offered_core_packs(version: Version) -> Vec<KnownPack> {
    core_versions(version)
        .map(|version| KnownPack {
            namespace: CORE_NAMESPACE.into(),
            id: CORE_ID.into(),
            version: version.into(),
        })
        .collect()
}

pub(super) fn can_omit_registry_nbt(packs: &[KnownPack], version: Version) -> bool {
    if version != Version::V1_21 && version.less(Version::V1_21_5) {
        return false;
    }
    // Some clients in the existing 1.21.5–26.2 range return another version
    // token for their core pack. The releases with verified canonical data
    // use the exact token that was advertised.
    let require_exact = version == Version::V1_21 || version.more_or_equal(Version::V26_3);
    packs.iter().any(|pack| {
        pack.namespace == CORE_NAMESPACE
            && pack.id == CORE_ID
            && (!require_exact || core_versions(version).any(|offered| offered == pack.version))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_767_offers_both_verified_releases() {
        let offers = offered_core_packs(Version::V1_21);
        assert_eq!(offers.len(), 2);
        assert_eq!(offers[0].version, "1.21");
        assert_eq!(offers[1].version, "1.21.1");
        for pack in offers {
            assert!(can_omit_registry_nbt(&[pack], Version::V1_21));
        }
        assert!(!can_omit_registry_nbt(&[], Version::V1_21));
        let mut pack = offered_core_packs(Version::V1_21).remove(0);
        pack.version = "1.21.2".into();
        assert!(!can_omit_registry_nbt(&[pack], Version::V1_21));
    }

    #[test]
    fn other_releases_keep_their_pack_selection_policy() {
        let packs = offered_core_packs(Version::V26_1);
        assert!(can_omit_registry_nbt(&packs, Version::V26_2));
        assert!(!can_omit_registry_nbt(&packs, Version::V26_3));
        let packs = offered_core_packs(Version::V26_3);
        assert!(can_omit_registry_nbt(&packs, Version::V26_3));
        assert!(!can_omit_registry_nbt(&packs, Version::V1_21_2));
    }
}
