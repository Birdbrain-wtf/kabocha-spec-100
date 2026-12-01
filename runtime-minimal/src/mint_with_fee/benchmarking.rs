//! Benchmarks for MintWithFee. Worst case for `mint`: a fee account is given, both the
//! target and the fee account are new (so both are created), and the metadata is full.
use super::*;
use frame_benchmarking::v2::*;
use frame_system::RawOrigin;
use polkadot_sdk::{frame_benchmarking, frame_system, sp_runtime::traits::Zero};
use frame_support::{traits::Get, BoundedVec};

#[benchmarks]
mod benchmarks {
	use super::*;

	#[benchmark]
	fn mint() {
		let target: T::AccountId = account("target", 0, 0);
		let fee_target: T::AccountId = account("fee", 0, 0);
		FeePercent::<T>::put(BalanceOf::<T>::from(10u32));
		let amount: BalanceOf<T> = T::Currency::minimum_balance() * 1_000u32.into();
		let metadata: BoundedVec<u8, T::MaxMetadataSize> =
			alloc::vec![7u8; T::MaxMetadataSize::get() as usize].try_into().unwrap();

		#[extrinsic_call]
		_(RawOrigin::Root, target.clone(), Some(fee_target.clone()), amount, metadata);

		assert_eq!(T::Currency::free_balance(&target), amount);
		assert!(!T::Currency::free_balance(&fee_target).is_zero());
	}

	#[benchmark]
	fn change_fee_percent() {
		#[extrinsic_call]
		_(RawOrigin::Root, BalanceOf::<T>::from(5u32));

		assert_eq!(FeePercent::<T>::get(), BalanceOf::<T>::from(5u32));
	}
}
