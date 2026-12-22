# Vendored maths font

`STIXTwoMath-Regular.woff2` is STIX Two Math, version 2.13 b171, from the
STIX Fonts Project, licensed under the SIL Open Font License 1.1
([OFL.txt](OFL.txt)). It is copied unchanged from
<https://github.com/stipub/stixfonts>, release `v2.13b171` (commit
`744a22a4dd626cd14d75728aef34fc8ad7c85db0`), file
`fonts/static_otf_woff2/STIXTwoMath-Regular.woff2` (Git blob
`3b97c9c897e5f52c544eaf4e89ebb15c4f2c1c22`). `OFL.txt` is the licence file
of the same commit.

`inkinbox` embeds it and serves it from its own origin
(`fonts/STIXTwoMath-Regular.woff2`, CSP `font-src 'self'`) for the MathML
of maths references and readings. No CDN, no outbound request.
`tests/theme.rs` checks the SHA-256 values in [SHA256SUMS](SHA256SUMS).
