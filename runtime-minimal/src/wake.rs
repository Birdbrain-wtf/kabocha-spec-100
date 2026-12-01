//! The wake build: how a chain that makes no blocks gets onto spec 100.
//!
//! A collator can only swap in new code through a code substitute, and a substitute only
//! applies while it reports the same `spec_version` as the code on chain (28). So the wake
//! build is this runtime compiled with `--features wake`: it reports spec 28, and in its
//! first block it runs the full spec 100 upgrade and authorises the hash of the final
//! build. Anyone then calls `system.apply_authorized_upgrade` with the final build, and the
//! chain's `:code` and the relay's validation code agree again.
//!
//! The wake build also seats a fresh collator key of ours (`WAKE_AUTHORITY`) as the only
//! Aura authority until its first block is in. Both invulnerable seats at #8,330,558 are
//! Paul's (sub-identities VAL1 and VAL3 of JelliedOwl), so without this only his keys could
//! sign the block that wakes the chain. The seat is checked in three places, and all three
//! see it: the node's slot claim and import (`AuraApi::authorities`), the relay's validation
//! (`WakeSeal`, before aura-ext reads the authorities) and block execution (`hook`). The
//! migration `AdmitWakeCollator` then makes it a third invulnerable beside Paul's two.
//!
//! Without the feature, `hook` and `seat` are empty and everything behaves as normal.

use frame_support::traits::ExecuteBlock;
use polkadot_sdk::*;
use sp_runtime::traits::Block as BlockT;

use crate::{Block, Executive};

/// Unhashed key marking that the wake upgrade has run. The final build clears it.
pub const WAKE_MARKER: &[u8] = b":kabocha:woken";

/// Blake2-256 of the final (srtool, compressed) build the wake build authorises.
#[cfg(feature = "wake")]
pub const FINAL_CODE_HASH: [u8; 32] = include!("wake_target.in");

/// Public sr25519 key of the collator that authors the wake block (ours, generated 2026-10-07).
#[cfg(feature = "wake")]
pub const WAKE_AUTHORITY: [u8; 32] = include!("wake_authority.in");

/// Until the wake block has run, make `WAKE_AUTHORITY` the only Aura authority. Writes only
/// while the marker is absent, so it is a no-op from the wake block onwards.
#[inline]
pub fn seat() {
	#[cfg(feature = "wake")]
	{
		use codec::Encode;
		if sp_io::storage::get(WAKE_MARKER).is_some() {
			return;
		}
		let id = crate::AuraId::from(sp_core::sr25519::Public::from_raw(WAKE_AUTHORITY));
		let auths: frame_support::BoundedVec<crate::AuraId, <crate::Runtime as pallet_aura::Config>::MaxAuthorities> =
			frame_support::BoundedVec::truncate_from(alloc::vec![id]);
		pallet_aura::Authorities::<crate::Runtime>::put(auths.clone());
		// aura-ext keeps its own copy, private to the crate: same prefix, same encoding.
		sp_io::storage::set(&AURA_EXT_AUTHORITIES, &auths.encode());
	}
}

/// `twox128("AuraExt") ++ twox128("Authorities")`.
#[cfg(feature = "wake")]
const AURA_EXT_AUTHORITIES: [u8; 32] = [
	0x3c, 0x31, 0x1d, 0x57, 0xd4, 0xda, 0xf5, 0x29, 0x04, 0x61, 0x6c, 0xf6, 0x96, 0x48, 0x08, 0x1e, 0x5e, 0x06, 0x21, 0xc4, 0x86, 0x9a, 0xa6, 0x0c, 0x02, 0xbe, 0x9a, 0xdc, 0xc9, 0x8a, 0x0d, 0x1d,
];

/// Runs before the block is initialised, on every path that executes a block: authoring,
/// import and the relay's validation. The first time, it winds `LastRuntimeUpgrade` back
/// one spec so `Executive` sees an upgrade and runs `Unreleased` before any pallet hook.
#[inline]
pub fn hook() {
	#[cfg(feature = "wake")]
	{
		use codec::Encode;
		if sp_io::storage::get(WAKE_MARKER).is_some() {
			return;
		}
		seat();
		sp_io::storage::set(WAKE_MARKER, &1u8.encode());
		frame_system::LastRuntimeUpgrade::<crate::Runtime>::mutate(|last| {
			if let Some(info) = last {
				info.spec_version = codec::Compact(info.spec_version.0.saturating_sub(1));
			}
		});
	}
}

/// `Executive` with `hook` in front. Used by the `Core` API and by `validate_block`.
pub struct WakeExecutive;
impl ExecuteBlock<Block> for WakeExecutive {
	fn verify_and_remove_seal(block: &mut <Block as BlockT>::LazyBlock) {
		<Executive as ExecuteBlock<Block>>::verify_and_remove_seal(block)
	}

	fn execute_verified_block(block: <Block as BlockT>::LazyBlock) {
		hook();
		<Executive as ExecuteBlock<Block>>::execute_verified_block(block)
	}
}

/// The relay's block executor with the wake seat in front, so aura-ext checks the wake
/// block's seal against `WAKE_AUTHORITY`.
pub struct WakeSeal<I>(core::marker::PhantomData<I>);
impl<I: ExecuteBlock<Block>> ExecuteBlock<Block> for WakeSeal<I> {
	fn verify_and_remove_seal(block: &mut <Block as BlockT>::LazyBlock) {
		seat();
		I::verify_and_remove_seal(block)
	}

	fn execute_verified_block(block: <Block as BlockT>::LazyBlock) {
		I::execute_verified_block(block)
	}
}
