//! (kuna) The name of a device register that only its block is known of.
//!
//! `--svd` and the `block` directive state where a peripheral stands. An address in it
//! that no symbol names prints as the block and the offset, `PHY_190`, which is how a
//! manual lists it, and not as `dat_4800190`.

use std::collections::BTreeMap;

/// The blocks by first address: one past the last address, and the name.
#[derive(Debug, Default, Clone)]
pub struct RegisterBlocks(BTreeMap<u64, (u64, String)>);

impl RegisterBlocks {
    /// Add a block, unless it overlaps another one.
    pub fn insert(&mut self, addr: u64, size: u64, name: &str) -> Result<(), String> {
        let end = addr.checked_add(size).filter(|_| size > 0).ok_or("the block has no last address")?;
        if let Some((_, (_, other))) = self.0.range(..end).next_back().filter(|(_, (last, _))| *last > addr) {
            return Err(format!("the block overlaps {other}"));
        }
        self.0.insert(addr, (end, name.to_owned()));
        Ok(())
    }

    /// `PHY_190` for the address `0x190` into `PHY`.
    pub fn name(&self, addr: u64) -> Option<String> {
        let (first, (end, name)) = self.0.range(..=addr).next_back()?;
        (addr < *end).then(|| format!("{name}_{:x}", addr - first))
    }

}

#[cfg(test)]
mod tests {
    use super::RegisterBlocks;

    #[test]
    fn an_address_is_named_by_its_block() {
        let mut blocks = RegisterBlocks::default();
        blocks.insert(0x4000, 0x100, "PHY").unwrap();
        blocks.insert(0x4100, 0x10, "PHY_B").unwrap();
        assert!(blocks.insert(0x40ff, 2, "C").is_err() && blocks.insert(0x3000, 0x2000, "C").is_err());
        assert_eq!(blocks.name(0x4090).as_deref(), Some("PHY_90"));
        assert_eq!(blocks.name(0x4104).as_deref(), Some("PHY_B_4"));
        assert_eq!(blocks.name(0x4110), None);
    }
}
