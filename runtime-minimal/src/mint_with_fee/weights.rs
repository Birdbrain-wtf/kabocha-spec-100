//! Weights for MintWithFee, measured 25 November 2026 with frame-omni-bencher 0.24.0
//! (polkadot-stable2606-2 release, sha256 adb99802…a22e) against this runtime built with
//! `runtime-benchmarks`: 50 steps, 20 repeats, worst case (fee account given, both accounts
//! new, full metadata). Log: `rehearsal/bench-mint-with-fee.log`.
//!
//! Proof sizes are the measured ones. Execution time is the larger of the measurement and the
//! figure spec 28 carried (mint 42.99 µs measured vs 100.72 µs legacy, change_fee_percent
//! 4.39 µs vs 25.05 µs), because the measuring machine is not Parity's reference hardware.
//! Both calls need Root, so these figures only count against the block, never a fee.
use polkadot_sdk::*;
use frame_support::{traits::Get, weights::Weight};
use core::marker::PhantomData;

pub trait WeightInfo {
	fn mint() -> Weight;
	fn change_fee_percent() -> Weight;
}

pub struct SubstrateWeight<T>(PhantomData<T>);
impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	/// Storage: `MintWithFee::FeePercent` (r:1 w:0), `System::Account` (r:2 w:2).
	/// Measured proof 121 bytes, estimated 6,196.
	fn mint() -> Weight {
		Weight::from_parts(100_721_000, 6196)
			.saturating_add(T::DbWeight::get().reads(3u64))
			.saturating_add(T::DbWeight::get().writes(2u64))
	}

	/// Storage: `MintWithFee::FeePercent` (r:0 w:1). No proof.
	fn change_fee_percent() -> Weight {
		Weight::from_parts(25_050_000, 0).saturating_add(T::DbWeight::get().writes(1u64))
	}
}
