//! Everything that runs once, in the first block after Kabocha moves from spec 28
//! (polkadot-v0.9.37) to spec 100 (polkadot-stable2606).
//!
//! The order matters: balances that the removed pallets were holding are released before
//! those pallets' storage is wiped. Each step is safe to run on state it has already
//! migrated. The rehearsal on a fork of the live chain (`lab/kabocha-upgrade/rehearsal`)
//! checks the outcome account by account.

use alloc::vec::Vec;
use codec::{Decode, Encode};
use frame_support::{
	migrations::RemovePallet,
	parameter_types,
	traits::{
		GetStorageVersion, OnRuntimeUpgrade,
		PalletInfoAccess, ReservableCurrency, StorageVersion,
	},
	weights::Weight,
};
use polkadot_sdk::*;
use sp_core::H256;
use sp_runtime::traits::AccountIdConversion;

use crate::{
	AccountId, Balance, Balances, BlockNumber, Identity, Preimage,
	Democracy, Runtime, Scheduler,
};

type DbWeight = <Runtime as frame_system::Config>::DbWeight;

parameter_types! {
	pub const RelayScheduleName: &'static str = "RelaySchedule";
	pub const SupersigName: &'static str = "Supersig";
	pub const DmpQueueName: &'static str = "DmpQueue";
	/// Inactive-issuance tracking needs a checking account. Kabocha never teleported, so
	/// this one is empty and stays empty.
	pub CheckingAccount: AccountId = frame_support::PalletId(*b"py/xcmch").into_account_truncating();
}

/// The single upgrade from spec 28. Remove from the runtime once spec 100 is on chain.
pub type Unreleased = (
	QuietStateGuard,
	ClearPreviousBlockWeight,
	ReleaseRemovedPalletFunds,
	ReleaseOldDemocracyPreimages,
	pallet_democracy::migrations::v1::v1::Migration<Runtime>,
	RemovePallet<RelayScheduleName, DbWeight>,
	RemovePallet<SupersigName, DbWeight>,
	RemovePallet<DmpQueueName, DbWeight>,
	ClearAuthorshipUncles,
	ClearStaleRelaySnapshots,
	cumulus_pallet_aura_ext::migration::MigrateV0ToV1<Runtime>,
	pallet_balances::migration::MigrateToTrackInactive<Runtime, CheckingAccount>,
	cumulus_pallet_parachain_system::migration::Migration<Runtime>,
	cumulus_pallet_xcmp_queue::migration::v2::MigrationToV2<Runtime>,
	cumulus_pallet_xcmp_queue::migration::v3::MigrationToV3<Runtime>,
	cumulus_pallet_xcmp_queue::migration::v4::MigrationToV4<Runtime>,
	cumulus_pallet_xcmp_queue::migration::v5::MigrateV4ToV5<Runtime>,
	cumulus_pallet_xcmp_queue::migration::v6::MigrateV5ToV6<Runtime>,
	cumulus_pallet_xcmp_queue::migration::v7::MigrateV6ToV7<Runtime>,
	pallet_xcm::migration::v1::MigrateToV1<Runtime>,
	SetSafeXcmVersion,
	pallet_collator_selection::migration::v1::MigrateToV1<Runtime>,
	pallet_collator_selection::migration::v2::MigrationToV2<Runtime>,
	pallet_session::migrations::v1::MigrateV0ToV1<
		Runtime,
		pallet_session::migrations::v1::InitOffenceSeverity<Runtime>,
	>,
	pallet_multisig::migrations::v1::MigrateToV1<Runtime>,
	// The identities on chain already have the layout the current pallet reads (a
	// `Registration` with legacy fields and no username), so v0 -> v2 is a label change.
	SetStorageVersion<Identity, 0, 2>,
	// Scheduler and Agenda were empty at block 8,330,558, so v0 -> v4 is a label change.
	SetStorageVersion<Scheduler, 0, 4>,
	// Pallets that did not exist before start at their in-code version.
	InitNewPallet<Preimage>,
	// Last: the wake build authorises the final build, the final build tidies up after it.
	WakeStep,
);

#[cfg(feature = "wake")]
type WakeStep = (AdmitWakeCollator, AuthorizeFinalBuild);
#[cfg(not(feature = "wake"))]
type WakeStep = ClearWakeMarker;

/// Wake build only: authorise the final build's hash, so anyone can then supply it with
/// `system.apply_authorized_upgrade`. The version check stays on (28 -> 100).
#[cfg(feature = "wake")]
pub struct AuthorizeFinalBuild;
#[cfg(feature = "wake")]
impl OnRuntimeUpgrade for AuthorizeFinalBuild {
	fn on_runtime_upgrade() -> Weight {
		frame_system::Pallet::<Runtime>::do_authorize_upgrade(H256(crate::wake::FINAL_CODE_HASH), true);
		DbWeight::get().writes(1)
	}
}

/// Wake build only: make the wake collator a third invulnerable beside Paul's two, with its
/// Aura key registered, so it keeps authoring after the next session rotation. It goes first
/// in the queued keys, so the session after next starts with it. Safe to run twice.
#[cfg(feature = "wake")]
pub struct AdmitWakeCollator;
#[cfg(feature = "wake")]
impl OnRuntimeUpgrade for AdmitWakeCollator {
	fn on_runtime_upgrade() -> Weight {
		use sp_runtime::{traits::OpaqueKeys, KeyTypeId};
		let raw = crate::wake::WAKE_AUTHORITY;
		let who = AccountId::from(raw);
		let keys = crate::SessionKeys {
			aura: crate::AuraId::from(sp_core::sr25519::Public::from_raw(raw)),
		};
		let _ = pallet_collator_selection::Invulnerables::<Runtime>::try_mutate(|v| {
			if !v.contains(&who) {
				v.try_push(who.clone()).map_err(|_| ())?;
				v.sort();
			}
			Ok::<_, ()>(())
		});
		pallet_session::QueuedKeys::<Runtime>::mutate(|q| {
			if !q.iter().any(|(v, _)| v == &who) {
				q.insert(0, (who.clone(), keys.clone()));
			}
		});
		pallet_session::Validators::<Runtime>::mutate(|v| {
			if !v.contains(&who) {
				v.insert(0, who.clone());
			}
		});
		for id in <crate::SessionKeys as OpaqueKeys>::key_ids() {
			let id: KeyTypeId = *id;
			pallet_session::KeyOwner::<Runtime>::insert((id, keys.get_raw(id).to_vec()), who.clone());
		}
		pallet_session::NextKeys::<Runtime>::insert(&who, keys);
		DbWeight::get().reads_writes(4, 5)
	}
}

/// Spec 28 left `SafeXcmVersion` at 2, a version Kusama no longer decodes, and a runtime
/// upgrade does not run genesis, so the live chain would keep it. It is the version every
/// message is wrapped at until the destination has told us its own, so the first message to
/// Asset Hub would fail without this. Set it to the version this runtime speaks.
pub struct SetSafeXcmVersion;
impl OnRuntimeUpgrade for SetSafeXcmVersion {
	fn on_runtime_upgrade() -> Weight {
		let _ = pallet_xcm::Pallet::<Runtime>::force_default_xcm_version(
			crate::RuntimeOrigin::root(),
			Some(staging_xcm::latest::VERSION),
		);
		DbWeight::get().writes(1)
	}
}

/// Final build: drop the wake build's one-run marker.
pub struct ClearWakeMarker;
impl OnRuntimeUpgrade for ClearWakeMarker {
	fn on_runtime_upgrade() -> Weight {
		sp_io::storage::clear(crate::wake::WAKE_MARKER);
		DbWeight::get().writes(1)
	}
}

/// Spec 28 storage of the pallets being removed, read only so their funds can be released.
mod spec28 {
	use super::*;
	use frame_support::{storage_alias, Identity as IdentityHasher, Twox64Concat};

	// `#[storage_alias]` with a bare name uses it verbatim as the pallet prefix, which is
	// exactly how spec 28 stored these.
	/// `pallet_democracy::PreimageStatus` as it was in polkadot-v0.9.37.
	#[derive(Decode, Encode)]
	pub enum PreimageStatus {
		Missing(BlockNumber),
		Available {
			data: Vec<u8>,
			provider: AccountId,
			deposit: Balance,
			since: BlockNumber,
			expiry: Option<BlockNumber>,
		},
	}

	#[storage_alias]
	pub type Preimages = StorageMap<Democracy, IdentityHasher, H256, PreimageStatus>;

	/// Supersig id -> the deposit reserved on the supersig's own account.
	#[storage_alias]
	pub type TotalDeposit = StorageMap<Supersig, Twox64Concat, u128, Balance>;

	pub fn supersig_account(id: u128) -> AccountId {
		frame_support::PalletId(*b"id/susig").into_sub_account_truncating(id)
	}
}

/// Releases the deposits held by Supersig, which this upgrade removes (two empty
/// supersigs, 96 planck each). Democracy stays, so its vote locks are kept.
pub struct ReleaseRemovedPalletFunds;
impl OnRuntimeUpgrade for ReleaseRemovedPalletFunds {
	fn on_runtime_upgrade() -> Weight {
		let mut reads = 0u64;
		let mut writes = 0u64;
		for (id, deposit) in spec28::TotalDeposit::iter() {
			reads += 1;
			let account = spec28::supersig_account(id);
			let _ = <Balances as ReservableCurrency<AccountId>>::unreserve(&account, deposit);
			writes += 1;
		}
		log::info!(target: "runtime::kabocha", "released {} supersig deposits", writes);
		DbWeight::get().reads_writes(reads + 1, writes)
	}
}

/// Spec 28's Democracy kept proposal texts in its own `Preimages` map, with a deposit
/// reserved on whoever noted each one. The current Democracy reads texts from the Preimage
/// pallet and never touches that map again, so its entries would be dead and their deposits
/// reserved for good. At block 8,369,754: three texts, 0.255 KAB from one account, none
/// referenced by a proposal or an ongoing referendum, plus one `Missing` marker. Each
/// deposit goes back to its provider and the map is cleared.
pub struct ReleaseOldDemocracyPreimages;
impl OnRuntimeUpgrade for ReleaseOldDemocracyPreimages {
	fn on_runtime_upgrade() -> Weight {
		let mut reads = 0u64;
		let mut writes = 0u64;
		let entries: Vec<_> = spec28::Preimages::iter().collect();
		for (hash, status) in entries {
			reads += 1;
			if let spec28::PreimageStatus::Available { provider, deposit, .. } = status {
				let _ = <Balances as ReservableCurrency<AccountId>>::unreserve(&provider, deposit);
				writes += 1;
			}
			spec28::Preimages::remove(hash);
			writes += 1;
		}
		log::info!(target: "runtime::kabocha", "cleared {} old democracy preimages", reads);
		DbWeight::get().reads_writes(reads + 1, writes)
	}

	// Deposits are summed per provider first (review 2026-11-29: checking each deposit on its
	// own let a provider with three texts pass with two deposits still reserved). After the
	// upgrade each provider's reserve must be exactly what it was less everything returned.
	#[cfg(feature = "try-runtime")]
	fn pre_upgrade() -> Result<Vec<u8>, sp_runtime::TryRuntimeError> {
		let mut returned: Vec<(AccountId, Balance)> = Vec::new();
		for (_, status) in spec28::Preimages::iter() {
			if let spec28::PreimageStatus::Available { provider, deposit, .. } = status {
				match returned.iter_mut().find(|(who, _)| who == &provider) {
					Some((_, total)) => *total = total.saturating_add(deposit),
					None => returned.push((provider, deposit)),
				}
			}
		}
		let expected: Vec<(AccountId, Balance)> = returned
			.into_iter()
			.map(|(who, total)| {
				let reserved = <Balances as ReservableCurrency<AccountId>>::reserved_balance(&who);
				frame_support::ensure!(reserved >= total, "provider holds less than its deposits");
				Ok((who, reserved - total))
			})
			.collect::<Result<_, sp_runtime::TryRuntimeError>>()?;
		Ok(expected.encode())
	}

	#[cfg(feature = "try-runtime")]
	fn post_upgrade(state: Vec<u8>) -> Result<(), sp_runtime::TryRuntimeError> {
		let expected: Vec<(AccountId, Balance)> = Decode::decode(&mut &state[..]).map_err(|_| "decode")?;
		frame_support::ensure!(spec28::Preimages::iter_keys().next().is_none(), "old preimages remain");
		for (who, expect) in expected {
			let reserved = <Balances as ReservableCurrency<AccountId>>::reserved_balance(&who);
			frame_support::ensure!(reserved == expect, "provider's reserve is not its old reserve less its deposits");
		}
		Ok(())
	}
}

/// Checks only, changes nothing on chain. The upgrade assumes nothing is queued in the old
/// formats when the new code runs: `SetStorageVersion<Scheduler, 0, 4>` relabels an Agenda it
/// does not convert, and `ReleaseOldDemocracyPreimages` clears texts a live proposal would
/// still need. The data-conversion check runs against a fresh copy of the live chain, so it
/// fails here if the chain has drifted (review 2026-11-29). `scripts/pre-enact-check.mjs`
/// asks the same questions of the live chain just before the go-ahead.
pub struct QuietStateGuard;
impl OnRuntimeUpgrade for QuietStateGuard {
	fn on_runtime_upgrade() -> Weight {
		Weight::zero()
	}

	#[cfg(feature = "try-runtime")]
	fn pre_upgrade() -> Result<Vec<u8>, sp_runtime::TryRuntimeError> {
		let key = |pallet: &[u8], item: &[u8]| {
			[sp_io::hashing::twox_128(pallet), sp_io::hashing::twox_128(item)].concat()
		};
		let has_any = |prefix: Vec<u8>| {
			sp_io::storage::next_key(&prefix).map_or(false, |k| k.starts_with(&prefix))
		};
		frame_support::ensure!(!has_any(key(b"Scheduler", b"Agenda")), "Scheduler Agenda is not empty");
		frame_support::ensure!(!has_any(key(b"Scheduler", b"Lookup")), "Scheduler Lookup is not empty");
		let props = sp_io::storage::get(&key(b"Democracy", b"PublicProps")).unwrap_or_default();
		frame_support::ensure!(props.is_empty() || props[0] == 0, "a public proposal is waiting");
		frame_support::ensure!(
			sp_io::storage::get(&key(b"Democracy", b"NextExternal")).is_none(),
			"an external proposal is waiting"
		);
		// v0 `ReferendumInfo`: variant 0 is Ongoing, 1 is Finished.
		let refs = key(b"Democracy", b"ReferendumInfoOf");
		let mut at = refs.clone();
		while let Some(next) = sp_io::storage::next_key(&at) {
			if !next.starts_with(&refs) {
				break;
			}
			let value = sp_io::storage::get(&next).unwrap_or_default();
			frame_support::ensure!(value.first() != Some(&0), "a referendum is ongoing");
			at = next;
		}
		// The old texts are cleared in one block; keep that small enough to be sure it fits.
		let texts = key(b"Democracy", b"Preimages");
		let (mut at, mut bytes) = (texts.clone(), 0usize);
		while let Some(next) = sp_io::storage::next_key(&at) {
			if !next.starts_with(&texts) {
				break;
			}
			bytes += sp_io::storage::get(&next).map_or(0, |v| v.len());
			at = next;
		}
		frame_support::ensure!(bytes <= 1024 * 1024, "old Democracy texts exceed 1 MiB");
		log::info!(target: "runtime::kabocha", "quiet-state guard passed, old texts {} bytes", bytes);
		Ok(Vec::new())
	}
}

/// `Authorship::Uncles` and `DidSetUncles` went with uncle support.
pub struct ClearAuthorshipUncles;
impl OnRuntimeUpgrade for ClearAuthorshipUncles {
	fn on_runtime_upgrade() -> Weight {
		let prefix = sp_io::hashing::twox_128(b"Authorship");
		let mut removed = 0u64;
		for item in [b"Uncles".as_slice(), b"DidSetUncles".as_slice()] {
			let key = [prefix, sp_io::hashing::twox_128(item)].concat();
			sp_io::storage::clear(&key);
			removed += 1;
		}
		DbWeight::get().writes(removed)
	}
}

/// Two values the relay chain hands the parachain every block, stored in their 2022
/// layout (the host configuration has since gained async-backing parameters). Nothing
/// needs the old copies: `set_validation_data` writes fresh ones in the same block.
pub struct ClearStaleRelaySnapshots;
impl OnRuntimeUpgrade for ClearStaleRelaySnapshots {
	fn on_runtime_upgrade() -> Weight {
		let prefix = sp_io::hashing::twox_128(b"ParachainSystem");
		for item in [b"HostConfiguration".as_slice(), b"RelevantMessagingState".as_slice()] {
			sp_io::storage::clear(&[prefix, sp_io::hashing::twox_128(item)].concat());
		}
		DbWeight::get().writes(2)
	}
}

/// Moves a pallet's on-chain storage version from `FROM` to `TO` without touching its
/// data. Only for pallets whose stored layout is already what the new code reads.
pub struct SetStorageVersion<P, const FROM: u16, const TO: u16>(core::marker::PhantomData<P>);
impl<P: GetStorageVersion<InCodeStorageVersion = StorageVersion> + PalletInfoAccess, const FROM: u16, const TO: u16>
	OnRuntimeUpgrade for SetStorageVersion<P, FROM, TO>
{
	fn on_runtime_upgrade() -> Weight {
		if P::on_chain_storage_version() == FROM && P::in_code_storage_version() == TO {
			StorageVersion::new(TO).put::<P>();
			DbWeight::get().reads_writes(1, 1)
		} else {
			DbWeight::get().reads(1)
		}
	}
}

/// A pallet added in this upgrade starts at its in-code storage version.
pub struct InitNewPallet<P>(core::marker::PhantomData<P>);
impl<P: GetStorageVersion<InCodeStorageVersion = StorageVersion> + PalletInfoAccess>
	OnRuntimeUpgrade for InitNewPallet<P>
{
	fn on_runtime_upgrade() -> Weight {
		if P::on_chain_storage_version() == StorageVersion::new(0) {
			P::in_code_storage_version().put::<P>();
			DbWeight::get().reads_writes(1, 1)
		} else {
			DbWeight::get().reads(1)
		}
	}
}

pub struct ClearPreviousBlockWeight;
impl OnRuntimeUpgrade for ClearPreviousBlockWeight {
	fn on_runtime_upgrade() -> Weight {
		frame_system::BlockWeight::<Runtime>::kill();
		DbWeight::get().writes(1)
	}
}
