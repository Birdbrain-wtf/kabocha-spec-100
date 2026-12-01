use polkadot_sdk::*;
use frame_support::{dispatch::DispatchResult, traits::Currency};
use sp_runtime::traits::CheckedMul;
use frame_system::ensure_root;
pub use pallet::*;
pub mod weights;
#[cfg(feature = "runtime-benchmarks")]
mod benchmarking;
use weights::WeightInfo;
pub type BalanceOf<T> =
	<<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

#[frame_support::pallet]
pub mod pallet {
	use polkadot_sdk::{frame_system, frame_support};
	use super::*;
	use frame_support::pallet_prelude::*;
	use frame_system::pallet_prelude::*;

	#[pallet::config]
	pub trait Config: polkadot_sdk::frame_system::Config {
		type RuntimeEvent: From<Event<Self>> + IsType<<Self as polkadot_sdk::frame_system::Config>::RuntimeEvent>;
		type Currency: Currency<Self::AccountId>;
		type WeightInfo: WeightInfo;
		type MaxMetadataSize: Get<u32>;
	}

	#[pallet::pallet]
	
	pub struct Pallet<T>(_);

	#[pallet::event]
	#[pallet::generate_deposit(pub(super) fn deposit_event)]
	pub enum Event<T: Config> {
		/// the value have been minted on the target accout
		/// [target_account, value, metadata]
		ValueMinted(T::AccountId, BalanceOf<T>, BoundedVec<u8, T::MaxMetadataSize>),
		/// the fees have been minted on the nsm account
		/// [nsp_account, value, metadata]
		FeeMinted(T::AccountId, BalanceOf<T>, BoundedVec<u8, T::MaxMetadataSize>),
		/// the percentage have been changed
		/// [new_percentage]
		FeeChanged(BalanceOf<T>),
	}

	#[pallet::error]
	pub enum Error<T> {
		/// Overflow
		Overflow,
		/// Too long metadata
		TooLongMetadata,
	}

	#[pallet::storage]
	/// Holds the percentage of the amount that will be minted on the fee account (if provided)
	#[pallet::getter(fn fee_percent)]
	pub type FeePercent<T: Config> = StorageValue<_, BalanceOf<T>, ValueQuery>;

	#[pallet::genesis_config]
	pub struct GenesisConfig<T: Config> {
		pub fee_percent: BalanceOf<T>,
	}

	impl<T: Config> Default for GenesisConfig<T> {
		fn default() -> Self {
			GenesisConfig {
				fee_percent: 10u32.into(),
			}
		}
	}

	#[pallet::genesis_build]
	impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
		fn build(&self) {
			FeePercent::<T>::put(self.fee_percent);
		}
	}

	#[pallet::call]
	impl<T: Config> Pallet<T> {
		/// Mints the given amount of value on the target account,
		/// and mint a percent of the amount on the fee account, if provided
		///
		/// `mint` will increase the total issuance, and increase the amounts of the targets
		/// accounts.
		///
		/// The dispatch origin for this call must be `Signed` by the root.
		///
		/// # <weight>
		///
		/// Related functions:
		/// - `mint_to_account` can be one or two times, depending on if the fee account is provided
		///   or not.
		#[pallet::call_index(0)]
		#[pallet::weight(T::WeightInfo::mint())]
		pub fn mint(
			origin: OriginFor<T>,
			target_account: T::AccountId,
			fee_target_account: Option<T::AccountId>,
			#[pallet::compact] amount: BalanceOf<T>,
			metadata: BoundedVec<u8, T::MaxMetadataSize>,
		) -> DispatchResult {
			ensure_root(origin)?;

			if metadata.len() > 100 {
				return Err(Error::<T>::TooLongMetadata.into())
			}

			if let Some(fee_target_account) = fee_target_account {
				let fee_amount = (amount / 100u32.into())
					.checked_mul(&Self::fee_percent())
					.ok_or(Error::<T>::Overflow)?;

				Self::mint_to_account(&fee_target_account, fee_amount);

				Self::deposit_event(Event::<T>::FeeMinted(
					fee_target_account,
					fee_amount,
					metadata.clone(),
				));
			};

			Self::mint_to_account(&target_account, amount);

			Self::deposit_event(Event::<T>::ValueMinted(target_account, amount, metadata));

			Ok(())
		}

		/// Change the value of the fee percentage in storage
		///
		/// `set_fee` will change the value of the fee percentage in storage,
		/// affecting the next calls to `mint`
		///
		/// The dispatch origin for this call must be `Signed` by the root.
		#[pallet::call_index(1)]
		#[pallet::weight(T::WeightInfo::change_fee_percent())]
		pub fn change_fee_percent(
			origin: OriginFor<T>,
			percentage: BalanceOf<T>,
		) -> DispatchResult {
			ensure_root(origin)?;
			FeePercent::<T>::put(percentage);

			Self::deposit_event(Event::<T>::FeeChanged(percentage));

			Ok(())
		}
	}

	impl<T: Config> Pallet<T> {
		/// Mints the given amount on the target account
		///
		/// cannot fail
		fn mint_to_account(target_account: &T::AccountId, amount: BalanceOf<T>) {
			let negative_amount_imbalance = T::Currency::issue(amount);
			T::Currency::resolve_creating(target_account, negative_amount_imbalance);
		}
	}
}
