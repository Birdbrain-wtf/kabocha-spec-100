# Kabocha spec 100

This is the code KAB holders are voting on in **Kabocha referendum 13**. It is the runtime for spec 100, the first upgrade to Kabocha (parachain 2113 on Kusama) since 2022.

Vote, or follow the count: [birdbrain.wtf/networks/kabocha#ref-13](https://birdbrain.wtf/networks/kabocha#ref-13)

## What the referendum does

Referendum 13 makes one call, `parachainSystem.authorizeUpgrade`, with this hash:

```
0x5eff3ce13642b975e01ee0d6ddd5fb2cf69668356deef9f133d94260c7cd6637
```

That approves exactly one piece of code, the build of this repository at tag `minimal-v100-rc3`. Nothing else can be put on the chain with it. If the vote passes, anyone can then submit the code, and Kusama applies it about an hour later.

The referendum's proposal hash, `0x9c9a760d2aa07b0b5f28fa8cd56a731cb54c87a439e2c05c65d188bb31ccf1ce`, is the blake2-256 hash of the call `0x0102` followed by the code hash above. You can check that in Polkadot.js Apps under Developer, then Utilities.

## What changes

- Kabocha moves from the 2022 development kit (polkadot-v0.9.37) to `stable2606`, pinned to a commit that carries the security fixes listed in `docs/security-backports.json`.
- Privileged governance actions (fast-tracking, cancelling and blacklisting proposals, and approving treasury spends) need a passed referendum. On spec 28 any signed account could take them. The veto any holder could use is switched off.
- Public proposals and voting stay as they are. Democracy keeps its periods and the existing vote locks.
- KAB can leave the chain for Kusama Asset Hub (1000) and Kreivo (2281). The relay chain and the Coretime chain (1005) take instructions only, never KAB. Every other destination is refused.
- Balances, identities, supply and the mint pallet's settings carry over unchanged. No KAB is minted by the upgrade.

## Check the build yourself

The code is built with [srtool](https://github.com/paritytech/srtool), which gives the same bytes on any machine. The build runs in public on this repository's Actions tab, and the release for `minimal-v100-rc3` carries the code, its digest and the exact call.

To rebuild it yourself (Docker, about 25 minutes):

```
git clone https://github.com/Birdbrain-wtf/kabocha-spec-100 && cd kabocha-spec-100
git checkout minimal-v100-rc3
node scripts/check-security-backports.mjs
RUNTIME_DIR=runtime-minimal bash scripts/prepare-sdk.sh sdk
docker run --rm -v "$PWD/sdk:/build" -e PACKAGE=kabocha-runtime \
  -e RUNTIME_DIR=templates/kabocha-runtime paritytech/srtool:1.93.0 build --app --json
```

The `blake2_256` of the compressed runtime in the output should match the hash above.

## What is in this repository

| Path | What |
| --- | --- |
| `runtime-minimal/` | The runtime, exactly as built for the vote |
| `scripts/sdk-pin.sh` | The one polkadot-sdk commit it builds against |
| `scripts/prepare-sdk.sh` | Places the runtime in a clean SDK checkout at that commit |
| `scripts/check-security-backports.mjs` | Stops the build if a required upstream security fix is missing |
| `docs/security-backports.json` | The required fixes and the later upstream changes that were reviewed |
| `.github/workflows/srtool-minimal.yml` | The public reproducible build |

Before the vote, the upgrade was tested on copies of the live chain and on a test relay set up like Kusama: all 13,228 accounts and the total supply came through unchanged.

Licence: Apache-2.0. Questions and review are welcome as issues on this repository or in [#birdbrain:matrix.org](https://matrix.to/#/#birdbrain:matrix.org).
