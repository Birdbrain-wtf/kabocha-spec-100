# The one place the polkadot-sdk commit is named. Source, don't run.
# stable2606's latest tag (-3) lacks the XCM fix #11910, which landed on the release branch on
# 2026-10-22 as #13531, so this pins a commit, not a tag. It is the branch head on 2026-11-03,
# not the fix commit itself, for two later fixes: the balances dust handling that spec 100's
# lock release runs through (#12674), and the executor's rollback on a failed reserve transfer
# (#13601). Move to a tag once one contains them all.
# Moved 2026-11-25 to the xcmp-queue byte-capacity fix (#13816, backport #13957) for the reduced
# spec 100, with #13704 and #13230 already in (docs/security-backports.json).
# Any change here passes the security gate: node scripts/check-security-backports.mjs
SDK_BRANCH=stable2606
SDK_COMMIT=5de293516ac17c4375e3ae232c8a4cb1c3e9114b
