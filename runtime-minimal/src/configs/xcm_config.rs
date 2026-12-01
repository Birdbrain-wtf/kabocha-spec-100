use super::PriceForParentDelivery;
use crate::{
	AccountId, AllPalletsWithSystem, Balances, ParachainInfo, ParachainSystem, PolkadotXcm,
	Runtime, RuntimeCall, RuntimeEvent, RuntimeOrigin, WeightToFee, XcmpQueue,
};

use polkadot_sdk::{
	staging_xcm as xcm, staging_xcm_builder as xcm_builder, staging_xcm_executor as xcm_executor, *,
};

use alloc::vec::Vec;
use frame_support::{
	parameter_types,
	traits::{ConstU32, Contains, Equals, Everything, Nothing},
	weights::Weight,
};
use sp_runtime::traits::AccountIdConversion;
use frame_system::EnsureRoot;
use pallet_xcm::XcmPassthrough;
use polkadot_parachain_primitives::primitives::Sibling;
use polkadot_runtime_common::impls::ToAuthor;
use polkadot_sdk::{
	polkadot_sdk_frame::traits::Disabled,
	staging_xcm_builder::{DenyRecursively, DenyThenTry},
};
use xcm::latest::prelude::*;
use xcm_builder::{
	AccountId32Aliases, AllowExplicitUnpaidExecutionFrom, AllowKnownQueryResponses,
	AllowSubscriptionsFrom, AllowTopLevelPaidExecutionFrom,
	DenyReserveTransferToRelayChain, EnsureXcmOrigin, FixedWeightBounds,
	FrameTransactionalProcessor, FungibleAdapter, IsConcrete, NativeAsset, ParentIsPreset,
	RelayChainAsNative, SendXcmFeeToAccount, SiblingParachainAsNative,
	SiblingParachainConvertsVia, SignedAccountId32AsNative, SignedToAccountId32,
	SovereignSignedViaLocation, TakeWeightCredit, TrailingSetTopicAsId, UsingComponents,
	WithComputedOrigin, WithUniqueTopic, XcmFeeManagerFromComponents,
};
use xcm_executor::XcmExecutor;

/// Kusama Asset Hub: KAB may leave for it.
pub const ASSET_HUB_PARA_ID: u32 = 1000;
/// Kreivo: KAB may leave for it.
pub const KREIVO_PARA_ID: u32 = 2281;
/// Kusama's Coretime chain: governance may send it instructions (renewing or auto-renewing
/// Kabocha's core), but KAB may not go there.
pub const CORETIME_PARA_ID: u32 = 1005;

parameter_types! {
	pub const RelayLocation: Location = Location::parent();
	/// KAB, as this chain sees it. Asset Hub sees the same token as `(1, Parachain(2113))`.
	pub const KabLocation: Location = Location::here();
	pub const RelayNetwork: Option<NetworkId> = Some(NetworkId::Kusama);
	pub RelayChainOrigin: RuntimeOrigin = cumulus_pallet_xcm::Origin::Relay.into();
	pub UniversalLocation: InteriorLocation =
		[GlobalConsensus(NetworkId::Kusama), Parachain(ParachainInfo::parachain_id().into())].into();
	pub AssetHubLocation: Location = Location::new(1, [Parachain(ASSET_HUB_PARA_ID)]);
	/// Root, as an XCM origin. A referendum sends from here, and pays no delivery fee.
	pub const RootLocation: Location = Location::here();
	/// Delivery fees members pay go to the treasury rather than being burned.
	pub TreasuryAccount: AccountId = super::TreasuryPalletId::get().into_account_truncating();
}

/// Origins that pay no XCM delivery fee: only Root, so governance can register KAB on Asset Hub
/// without first finding KAB for a fee.
pub type WaivedLocations = Equals<RootLocation>;

/// Type for specifying how a `Location` can be converted into an `AccountId`. This is used
/// when determining ownership of accounts for asset transacting and when attempting to use XCM
/// `Transact` in order to determine the dispatch Origin.
pub type LocationToAccountId = (
	// The parent (Relay-chain) origin converts to the parent `AccountId`.
	ParentIsPreset<AccountId>,
	// Sibling parachain origins convert to AccountId via the `ParaId::into`.
	SiblingParachainConvertsVia<Sibling, AccountId>,
	// Straight up local `AccountId32` origins just alias directly to `AccountId`.
	AccountId32Aliases<RelayNetwork, AccountId>,
);

/// Means for transacting assets on this chain. The only asset this chain holds is KAB, so
/// the adapter matches KAB's own location, not the relay's (the template's default, which
/// would have keyed every KAB balance to KSM and let nothing cross).
pub type LocalAssetTransactor = FungibleAdapter<
	// Use this currency:
	Balances,
	// Use this currency when it is a fungible asset matching the given location or name:
	IsConcrete<KabLocation>,
	// Do a simple punn to convert an AccountId32 Location into a native chain account ID:
	LocationToAccountId,
	// Our chain's account ID type (we can't get away without mentioning it explicitly):
	AccountId,
	// We don't track any teleports.
	(),
>;

/// This is the type we use to convert an (incoming) XCM origin into a local `Origin` instance,
/// ready for dispatching a transaction with Xcm's `Transact`. There is an `OriginKind` which can
/// biases the kind of local `Origin` it will become.
pub type XcmOriginToTransactDispatchOrigin = (
	// Sovereign account converter; this attempts to derive an `AccountId` from the origin location
	// using `LocationToAccountId` and then turn that into the usual `Signed` origin. Useful for
	// foreign chains who want to have a local sovereign account on this chain which they control.
	SovereignSignedViaLocation<LocationToAccountId, RuntimeOrigin>,
	// Native converter for Relay-chain (Parent) location; will convert to a `Relay` origin when
	// recognized.
	RelayChainAsNative<RelayChainOrigin, RuntimeOrigin>,
	// Native converter for sibling Parachains; will convert to a `SiblingPara` origin when
	// recognized.
	SiblingParachainAsNative<cumulus_pallet_xcm::Origin, RuntimeOrigin>,
	// Native signed account converter; this just converts an `AccountId32` origin into a normal
	// `RuntimeOrigin::Signed` origin of the same 32-byte value.
	SignedAccountId32AsNative<RelayNetwork, RuntimeOrigin>,
	// Xcm origins can be represented natively under the Xcm pallet's Xcm origin.
	XcmPassthrough<RuntimeOrigin>,
);

parameter_types! {
	// One XCM operation is 1_000_000_000 weight - almost certainly a conservative estimate.
	pub UnitWeightCost: Weight = Weight::from_parts(1_000_000_000, 64 * 1024);
	pub const MaxInstructions: u32 = 100;
	pub const MaxAssetsIntoHolding: u32 = 64;
}

pub struct ParentOrParentsExecutivePlurality;
impl Contains<Location> for ParentOrParentsExecutivePlurality {
	fn contains(location: &Location) -> bool {
		matches!(location.unpack(), (1, []) | (1, [Plurality { id: BodyId::Executive, .. }]))
	}
}

pub struct ParentRelayOrSiblingParachains;
impl Contains<Location> for ParentRelayOrSiblingParachains {
	fn contains(location: &Location) -> bool {
		matches!(location.unpack(), (1, []) | (1, [Parachain(_)]))
	}
}

/// Only KAB may be reserve-transferred out, by anyone. `pallet_xcm` checks this with the
/// sender's location, not the destination's, so where KAB may go is decided by the router.
pub struct OnlyKab;
impl Contains<(Location, Vec<Asset>)> for OnlyKab {
	fn contains((_origin, assets): &(Location, Vec<Asset>)) -> bool {
		!assets.is_empty() && assets.iter().all(|asset| asset.id.0 == KabLocation::get())
	}
}

/// Messages leave this chain for four places and nowhere else: the relay, Kusama Asset Hub,
/// Kreivo and the Coretime chain. KAB may only travel to Asset Hub and Kreivo: no message to
/// the relay or the Coretime chain may carry KAB as a reserve asset (neither holds KAB, so the
/// transfer would strand it in that chain's account here). The relay and the Coretime chain
/// take instructions only, such as paying for and renewing Kabocha's core with the KSM its own
/// account holds there. Anything else is refused before it reaches a queue, and `pallet_xcm`
/// reports `Unreachable` with nothing moved. Another destination is a runtime upgrade.
pub struct AllowedDestinations<Inner>(core::marker::PhantomData<Inner>);
impl<Inner: SendXcm> SendXcm for AllowedDestinations<Inner> {
	type Ticket = Inner::Ticket;
	fn validate(
		dest: &mut Option<Location>,
		msg: &mut Option<Xcm<()>>,
	) -> SendResult<Self::Ticket> {
		let carries_reserve_asset = msg.as_ref().map_or(false, |m| carries_reserve_asset(&m.0));
		match dest.as_ref().map(|d| d.unpack()) {
			Some((1, [])) if !carries_reserve_asset => Inner::validate(dest, msg),
			Some((1, [Parachain(CORETIME_PARA_ID)])) if !carries_reserve_asset =>
				Inner::validate(dest, msg),
			Some((1, [Parachain(ASSET_HUB_PARA_ID)])) | Some((1, [Parachain(KREIVO_PARA_ID)])) =>
				Inner::validate(dest, msg),
			_ => Err(SendError::NotApplicable),
		}
	}
	fn deliver(ticket: Self::Ticket) -> Result<XcmHash, SendError> {
		Inner::deliver(ticket)
	}
}

/// True if any instruction, including those nested in an appendix or error handler, deposits a
/// reserve asset at the destination. Reviewed 2026-11-29: a top-level check alone would miss a
/// Root `send` that hides `ReserveAssetDeposited` inside `SetAppendix`.
fn carries_reserve_asset<C>(xcm: &[Instruction<C>]) -> bool {
	xcm.iter().any(|i| match i {
		ReserveAssetDeposited(_) => true,
		SetAppendix(inner) | SetErrorHandler(inner) => carries_reserve_asset(&inner.0),
		_ => false,
	})
}

// No `RespectSuspension` (review 2026-11-29 suggested it): in this SDK a barrier refusal makes
// the message fail and be dropped, so `polkadotXcm.forceSuspension` would lose messages rather
// than hold them. The emergency pause is `xcmpQueue.suspendXcmExecution` (Root only): the
// message queue holds messages from Asset Hub and Kreivo and delivers them on resume
// (`QueuePausedQuery = NarrowOriginToSibling<XcmpQueue>`), as on Asset Hub itself.
pub type Barrier = TrailingSetTopicAsId<
	DenyThenTry<
		DenyRecursively<DenyReserveTransferToRelayChain>,
		(
			TakeWeightCredit,
			// Replies to queries this chain sent (version discovery, transfer reports).
			AllowKnownQueryResponses<PolkadotXcm>,
			WithComputedOrigin<
				(
					AllowTopLevelPaidExecutionFrom<Everything>,
					AllowExplicitUnpaidExecutionFrom<ParentOrParentsExecutivePlurality>,
					// ^^^ Parent and its exec plurality get free execution
					// The relay and sibling chains may ask to be told our XCM version.
					AllowSubscriptionsFrom<ParentRelayOrSiblingParachains>,
				),
				UniversalLocation,
				ConstU32<8>,
			>,
		),
	>,
>;

pub struct XcmConfig;
impl xcm_executor::Config for XcmConfig {
	type RuntimeCall = RuntimeCall;
	type XcmSender = XcmRouter;
	type XcmEventEmitter = PolkadotXcm;
	// How to withdraw and deposit an asset.
	type AssetTransactor = LocalAssetTransactor;
	type OriginConverter = XcmOriginToTransactDispatchOrigin;
	type IsReserve = NativeAsset;
	type IsTeleporter = (); // Teleporting is disabled.
	type UniversalLocation = UniversalLocation;
	type Barrier = Barrier;
	type Weigher = FixedWeightBounds<UnitWeightCost, RuntimeCall, MaxInstructions>;
	// Execution on this chain is paid for in KAB.
	type Trader =
		UsingComponents<WeightToFee, KabLocation, AccountId, Balances, ToAuthor<Runtime>>;
	type ResponseHandler = PolkadotXcm;
	type AssetTrap = PolkadotXcm;
	type SubscriptionService = PolkadotXcm;
	type PalletInstancesInfo = AllPalletsWithSystem;
	type MaxAssetsIntoHolding = MaxAssetsIntoHolding;
	type AssetLocker = ();
	type AssetExchanger = ();
	type FeeManager = XcmFeeManagerFromComponents<
		WaivedLocations,
		SendXcmFeeToAccount<LocalAssetTransactor, TreasuryAccount>,
	>;
	type MessageExporter = ();
	type UniversalAliases = Nothing;
	type CallDispatcher = RuntimeCall;
	type SafeCallFilter = Everything;
	type Aliasers = Nothing;
	type TransactionalProcessor = FrameTransactionalProcessor;
	type HrmpNewChannelOpenRequestHandler = ();
	type HrmpChannelAcceptedHandler = ();
	type HrmpChannelClosingHandler = ();
	type XcmRecorder = PolkadotXcm;
}

/// Converts a local signed origin into an XCM location. Forms the basis for local origins
/// sending/executing XCMs.
pub type LocalOriginToLocation = SignedToAccountId32<RuntimeOrigin, AccountId, RelayNetwork>;

/// The means for routing XCM messages which are not for local execution into the right message
/// queues.
pub type XcmRouter = WithUniqueTopic<
	AllowedDestinations<(
		// Two routers - use UMP to communicate with the relay chain:
		cumulus_primitives_utility::ParentAsUmp<ParachainSystem, PolkadotXcm, PriceForParentDelivery>,
		// ..and XCMP to communicate with the sibling chains.
		XcmpQueue,
	)>,
>;

impl pallet_xcm::Config for Runtime {
	type RuntimeEvent = RuntimeEvent;
	// Only Root (a passed referendum) may send a raw XCM message. Members move KAB with the
	// transfer calls, which go through `ExecuteXcmOrigin` and the reserve-transfer filter.
	type SendXcmOrigin = EnsureXcmOrigin<RuntimeOrigin, ()>;
	type XcmRouter = XcmRouter;
	type ExecuteXcmOrigin = EnsureXcmOrigin<RuntimeOrigin, LocalOriginToLocation>;
	type XcmExecuteFilter = Nothing;
	// ^ Disable dispatchable execute on the XCM pallet.
	// Needs to be `Everything` for local testing.
	type XcmExecutor = XcmExecutor<XcmConfig>;
	// Teleporting is disabled at the executor (`IsTeleporter = ()`); say so here too.
	type XcmTeleportFilter = Nothing;
	type XcmReserveTransferFilter = OnlyKab;
	type Weigher = FixedWeightBounds<UnitWeightCost, RuntimeCall, MaxInstructions>;
	type UniversalLocation = UniversalLocation;
	type RuntimeOrigin = RuntimeOrigin;
	type RuntimeCall = RuntimeCall;

	const VERSION_DISCOVERY_QUEUE_SIZE: u32 = 100;
	// ^ Override for AdvertisedXcmVersion default
	type AdvertisedXcmVersion = pallet_xcm::CurrentXcmVersion;
	type Currency = Balances;
	type CurrencyMatcher = ();
	type TrustedLockers = ();
	type SovereignAccountOf = LocationToAccountId;
	type MaxLockers = ConstU32<8>;
	type WeightInfo = crate::weights::pallet_xcm::WeightInfo<Runtime>;
	type AdminOrigin = EnsureRoot<AccountId>;
	type MaxRemoteLockConsumers = ConstU32<0>;
	type RemoteLockConsumerIdentifier = ();
	// Aliasing is disabled: xcm_executor::Config::Aliasers is set to `Nothing`.
	type AuthorizedAliasConsideration = Disabled;
}

impl cumulus_pallet_xcm::Config for Runtime {
	type RuntimeEvent = RuntimeEvent;
	type XcmExecutor = XcmExecutor<XcmConfig>;
}
