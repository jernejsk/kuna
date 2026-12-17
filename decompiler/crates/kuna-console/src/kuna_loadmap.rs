//! (kuna) A memory map for a headerless image: regions of initialized bytes
//! placed at caller-stated addresses, unbacked zero-filled regions (RAM or
//! peripheral blocks), explicit entry points, and hardware vector tables.
//!
//! A caller builds a [`LoadMap`] and passes it to
//! `kuna_console::engine::Bootstrap::memory_map`. Each backed region carries
//! its own bytes (`Arc<[u8]>`), so a single map can combine slices of one
//! file, separate firmware images, or buffers built in memory without Kuna
//! touching the filesystem.
//!
//! All regions attach to the target's default code space (suited to
//! unified-address-space targets such as ARM, x86, RISC-V, MIPS, PowerPC and
//! MSP430; on Harvard architectures with separate data spaces, RAM and
//! peripheral spaces are not modeled here). Addresses in [`LoadMap`] are in
//! the target's address units, as `bootstrap_from_raw`'s base and entries are,
//! while sizes are in bytes; once loaded, `MappedBytes` and whole-image walks
//! (`ImageView`) operate in byte offsets.

use std::sync::Arc;

use crate::engine::ArmIsa;

/// The regions of memory an image occupies and the entries and vector tables
/// that seed function discovery.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadMap {
    /// The regions, which must not overlap in memory.
    pub regions: Vec<LoadRegion>,
    /// Addresses where code starts, each inside an executable region.
    pub entries: Vec<LoadEntry>,
    /// Hardware vector tables whose handlers seed discovery alongside
    /// `entries`.
    pub vector_tables: Vec<VectorTable>,
    /// Code this load does not hold (a ROM an overlay calls into), as
    /// `(address, size)` in address units: no bytes, no discovery.
    pub absent: Vec<(u64, u64)>,
    /// Named entry points inside `absent`: functions known by address only.
    pub externals: Vec<LoadEntry>,
}

impl LoadMap {
    /// An empty memory map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Is `address` (address units) inside an absent range?
    pub fn is_absent(&self, address: u64) -> bool {
        self.absent.iter().any(|&(at, size)| address >= at && address - at < size)
    }

    /// Append a region to the map.
    pub fn region(mut self, region: LoadRegion) -> Self {
        self.regions.push(region);
        self
    }

    /// Append a discovery entry to the map.
    pub fn entry(mut self, entry: LoadEntry) -> Self {
        self.entries.push(entry);
        self
    }

    /// Append a vector table to the map.
    pub fn vector_table(mut self, table: VectorTable) -> Self {
        self.vector_tables.push(table);
        self
    }
}

/// One address range of a [`LoadMap`]. Addresses are in the target's address
/// units (scaled to byte offsets in
/// [`kuna_sleigh::kuna_mappedimage::MappedRegion`] during loading).
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadRegion {
    /// Where the region's first byte loads, in the target's address units.
    pub address: u64,
    /// Where the region's bytes come from (and its length in bytes).
    pub bytes: RegionBytes,
    /// The region may be written. A byte-backed region without it is
    /// read-only, so loads from it fold into constants.
    pub write: bool,
    /// The region holds code. Zero-filled regions may also be marked
    /// executable (`CODE | NOLOAD`, matching uninitialized executable RAM).
    pub execute: bool,
    /// Every access to the region is a device access the decompiler keeps.
    /// Only a zero-filled region may be volatile.
    pub volatile: bool,
    /// On 32-bit ARM, the decode mode of the region's code where nothing
    /// else states one; `None` takes the load's ISA. Only an executable
    /// region may state it.
    pub isa: Option<ArmIsa>,
    /// The region's name, reported where an object file's section names are.
    pub name: Option<String>,
}

impl LoadRegion {
    /// A region of initialized `bytes` loaded at `address`. Defaults to
    /// read-only, non-executable, and non-volatile.
    pub fn bytes(address: u64, bytes: impl Into<Arc<[u8]>>) -> Self {
        Self {
            address,
            bytes: RegionBytes::Bytes(bytes.into()),
            write: false,
            execute: false,
            volatile: false,
            isa: None,
            name: None,
        }
    }

    /// A zero-filled region of `size` bytes at `address` with no backing
    /// bytes (such as RAM or a peripheral block). Defaults to writable,
    /// non-executable, and non-volatile.
    pub fn zero_filled(address: u64, size: u64) -> Self {
        Self {
            address,
            bytes: RegionBytes::Zero(size),
            write: true,
            execute: false,
            volatile: false,
            isa: None,
            name: None,
        }
    }

    /// The region's length in bytes.
    pub fn size(&self) -> u64 {
        match &self.bytes {
            RegionBytes::Bytes(data) => data.len() as u64,
            RegionBytes::Zero(size) => *size,
        }
    }

    /// Set whether the region may be written at run time.
    pub fn writable(mut self, write: bool) -> Self {
        self.write = write;
        self
    }

    /// Set whether the region holds executable code.
    pub fn executable(mut self, execute: bool) -> Self {
        self.execute = execute;
        self
    }

    /// Set whether every access to the region is a volatile device access.
    pub fn volatile(mut self, volatile: bool) -> Self {
        self.volatile = volatile;
        self
    }

    /// Set the 32-bit ARM decode mode of the region's code where nothing
    /// else states one (an entry's mode, a `BLX` target's): the region's
    /// default in place of the load's ISA.
    pub fn isa(mut self, isa: ArmIsa) -> Self {
        self.isa = Some(isa);
        self
    }

    /// Name the region.
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
}

/// Where a [`LoadRegion`]'s bytes come from.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegionBytes {
    /// Initialized bytes loaded at the region's address.
    Bytes(Arc<[u8]>),
    /// No backing bytes: `size` bytes of memory whose contents are unknown,
    /// such as RAM or a peripheral block. It reads as zeros but is never
    /// read-only.
    Zero(u64),
}

/// An address where code starts, with the optional name the function takes.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadEntry {
    /// The entry's address. On 32-bit ARM, bit 0 set makes it a Thumb entry
    /// at the even address below.
    pub address: u64,
    /// The function's name; `None` takes Kuna's generated name.
    pub name: Option<String>,
    /// On 32-bit ARM, the entry's decode mode, the strongest statement of a
    /// mode there is: it beats a call's mode, the region's and the load's.
    /// `None` takes bit 0 of `address` (set: Thumb), else what discovery and
    /// the region decide. `Arm` with bit 0 set is refused.
    pub isa: Option<ArmIsa>,
}

impl LoadEntry {
    /// An entry at `address` that takes Kuna's generated name.
    pub fn new(address: u64) -> Self {
        Self {
            address,
            name: None,
            isa: None,
        }
    }

    /// Give the entry an explicit symbol name.
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// State the entry's 32-bit ARM decode mode.
    pub fn isa(mut self, isa: ArmIsa) -> Self {
        self.isa = Some(isa);
        self
    }

    /// The mode the entry states on 32-bit ARM: [`Self::isa`], else Thumb for
    /// an odd address; `Err` when the two contradict.
    pub fn stated_isa(&self) -> Result<Option<ArmIsa>, String> {
        let odd = self.address & 1 != 0;
        match (self.isa, odd) {
            (Some(ArmIsa::Arm), true) => Err(format!(
                "entry 0x{:x} is a Thumb address (bit 0 set) but states arm",
                self.address
            )),
            (Some(isa), _) => Ok(Some(isa)),
            (None, true) => Ok(Some(ArmIsa::Thumb)),
            (None, false) => Ok(None),
        }
    }
}

/// A hardware vector table whose handler pointers seed discovery alongside
/// explicit [`LoadEntry`] entries.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VectorTable {
    /// A Cortex-M vector table: word 0 is the initial stack pointer, then one
    /// Thumb handler pointer per slot. Slot 1's handler takes `Reset_Handler`;
    /// another system exception's handler (slots 2–7, 11–12, 14–15, where slot
    /// 7 is ARMv8-M `SecureFault_Handler` and is reserved/zero on ARMv6-M and
    /// ARMv7-M) takes its CMSIS name only when no other slot number across any
    /// table points at it. An explicit [`LoadEntry`] name beats either, and
    /// the first table in the map keeps a CMSIS name two tables would both
    /// claim.
    #[non_exhaustive]
    CortexM {
        /// The table's address, in a byte-backed region and aligned to 4.
        address: u64,
        /// The number of slots, counting the stack pointer, from 2 to 512.
        /// `None` scans up to 512 slots within the containing byte-backed
        /// region, stopping at the first word that is neither zero nor a Thumb
        /// pointer into an executable region, or at the lowest handler address
        /// at or above `address`.
        slots: Option<u32>,
    },
    /// A classic ARM exception table (ARMv4 to ARMv7-A/R): eight A32
    /// instructions, each `B <handler>` or `LDR PC, [PC, #±imm]` with its
    /// handler's address in a literal word. A literal with bit 0 set is a
    /// Thumb handler; FIQ code in place in the last slot is an A32 handler at
    /// the slot; any other slot (`B .`, a reserved word) seeds nothing. The slots decode as A32 whatever the load's mode, and
    /// the handlers start in their own mode, with CMSIS-Core(A) style names
    /// (`Reset_Handler`, `Undef_Handler`, `SVC_Handler`, `PAbt_Handler`,
    /// `DAbt_Handler`, `IRQ_Handler`, `FIQ_Handler`) on a Cortex-M table's
    /// terms. Slot 0 must reach a handler.
    #[non_exhaustive]
    Arm {
        /// The table's address, in a byte-backed executable region and aligned to 4.
        address: u64,
    },
}

impl VectorTable {
    /// A Cortex-M vector table at `address`, scanning up to 512 slots within
    /// its containing region until the handler run ends or reaches the lowest
    /// handler at or above `address`.
    pub fn cortex_m(address: u64) -> Self {
        Self::CortexM {
            address,
            slots: None,
        }
    }

    /// A Cortex-M vector table at `address` with an explicit slot count
    /// (counting the initial stack pointer, from 2 to 512).
    pub fn cortex_m_with_slots(address: u64, slots: u32) -> Self {
        Self::CortexM {
            address,
            slots: Some(slots),
        }
    }

    /// A classic ARM exception table at `address`.
    pub fn arm(address: u64) -> Self {
        Self::Arm { address }
    }

    /// The table's address in target address units.
    pub fn address(&self) -> u64 {
        match *self {
            Self::CortexM { address, .. } | Self::Arm { address } => address,
        }
    }

    /// The caller-stated slot count, or `None` when the scan stops
    /// automatically (a classic ARM table always has eight).
    pub fn slots(&self) -> Option<u32> {
        match *self {
            Self::CortexM { slots, .. } => slots,
            Self::Arm { .. } => Some(8),
        }
    }
}
