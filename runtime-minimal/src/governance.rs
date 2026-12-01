use polkadot_sdk::*;
use frame_support::{parameter_types, traits::{ConstU32, ConstBool, NeverEnsureOrigin}};
use frame_system::{EnsureRoot, EnsureSigned};
use crate::*;
parameter_types! {
 pub const LaunchPeriod: BlockNumber = 14_400;
 pub const VotingPeriod: BlockNumber = 50_400;
 pub const VoteLockingPeriod: BlockNumber = 7_200;
 pub const EnactmentPeriod: BlockNumber = 7_200;
 pub const FastTrackVotingPeriod: BlockNumber = 21_600;
 pub const CooloffPeriod: BlockNumber = 50_400;
 pub const MinimumDeposit: Balance = 10 * UNIT;
 pub const MaxMetadataSize: u32 = 100;
}
impl pallet_democracy::Config for Runtime {
 type RuntimeEvent = RuntimeEvent;
 type Currency = Balances;
 type EnactmentPeriod = EnactmentPeriod;
 type LaunchPeriod = LaunchPeriod;
 type VotingPeriod = VotingPeriod;
 type VoteLockingPeriod = VoteLockingPeriod;
 type MinimumDeposit = MinimumDeposit;
 type InstantAllowed = ConstBool<false>;
 type FastTrackVotingPeriod = FastTrackVotingPeriod;
 type CooloffPeriod = CooloffPeriod;
 type MaxVotes = ConstU32<100>;
 type MaxProposals = ConstU32<100>;
 type MaxDeposits = ConstU32<1000>;
 type MaxBlacklisted = ConstU32<100>;
 type SubmitOrigin = EnsureSigned<AccountId>;
 type ExternalOrigin = EnsureRoot<AccountId>;
 type ExternalMajorityOrigin = EnsureRoot<AccountId>;
 type ExternalDefaultOrigin = EnsureRoot<AccountId>;
 type FastTrackOrigin = EnsureRoot<AccountId>;
 type InstantOrigin = EnsureRoot<AccountId>;
 type CancellationOrigin = EnsureRoot<AccountId>;
 type BlacklistOrigin = EnsureRoot<AccountId>;
 type CancelProposalOrigin = EnsureRoot<AccountId>;
 type VetoOrigin = NeverEnsureOrigin<AccountId>;
 type PalletsOrigin = OriginCaller;
 type Slash = Treasury;
 type Scheduler = Scheduler;
 type Preimages = Preimage;
 type WeightInfo = pallet_democracy::weights::SubstrateWeight<Runtime>;
}
impl crate::mint_with_fee::Config for Runtime {
 type RuntimeEvent = RuntimeEvent;
 type Currency = Balances;
 type WeightInfo = crate::mint_with_fee::weights::SubstrateWeight<Runtime>;
 type MaxMetadataSize = MaxMetadataSize;
}
