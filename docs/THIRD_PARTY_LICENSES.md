# Third-party components

Generated inventory of components shipped in StatSEM builds (Rust engine and desktop shell crates reachable in normal builds; npm production dependencies of the frontend). Regenerate before each release.

## Embedded assets and references

| Component | License | Notes |
|---|---|---|
| SQLite (via `libsqlite3-sys`, bundled) | Public domain | Compiled into the engine. |
| Inter, JetBrains Mono, Roboto fonts | SIL OFL 1.1 | `frontend/src/assets/fonts/OFL-*.txt`. |
| Material Symbols Outlined font | Apache-2.0 | `frontend/src/assets/MaterialSymbolsOutlined.woff2`. |
| DejaVu Serif fonts (PDF reports) | Bitstream Vera / DejaVu license | `frontend/src/assets/report-fonts`. |
| SPSS system-file format | — | Reader implemented from the GNU PSPP documentation of the format; no PSPP or ReadStat code is included. |
| Numerical references | see `backend-rust/THIRD_PARTY_NOTICES.md` | SciPy/NumPy/Boost-derived constants and algorithms. |

## Packages

| Ecosystem | Package | Version | License |
|---|---|---|---|
| Rust | adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| Rust | aho-corasick | 1.1.5 | Unlicense OR MIT |
| Rust | alloc-no-stdlib | 2.0.4 | BSD-3-Clause |
| Rust | alloc-stdlib | 0.2.4 | BSD-3-Clause |
| Rust | android_log-sys | 0.3.2 | MIT OR Apache-2.0 |
| Rust | android_logger | 0.15.1 | MIT OR Apache-2.0 |
| Rust | android_system_properties | 0.1.6 | MIT OR Apache-2.0 |
| Rust | anyhow | 1.0.104 | MIT OR Apache-2.0 |
| Rust | approx | 0.5.1 | Apache-2.0 |
| Rust | atk | 0.18.2 | MIT |
| Rust | atk-sys | 0.18.2 | MIT |
| Rust | atoi_simd | 0.18.1 | MIT OR Apache-2.0 |
| Rust | atomic-waker | 1.1.2 | Apache-2.0 OR MIT |
| Rust | autocfg | 1.5.1 | Apache-2.0 OR MIT |
| Rust | base64 | 0.21.7 | MIT OR Apache-2.0 |
| Rust | base64 | 0.22.1 | MIT OR Apache-2.0 |
| Rust | base64 | 0.23.1 | MIT OR Apache-2.0 |
| Rust | bindgen | 0.72.1 | BSD-3-Clause |
| Rust | bit-set | 0.8.0 | Apache-2.0 OR MIT |
| Rust | bit-vec | 0.8.0 | Apache-2.0 OR MIT |
| Rust | bitflags | 2.13.2 | MIT OR Apache-2.0 |
| Rust | bitflags | 1.3.2 | MIT/Apache-2.0 |
| Rust | block-buffer | 0.10.4 | MIT OR Apache-2.0 |
| Rust | block2 | 0.6.2 | MIT |
| Rust | brotli | 8.0.4 | BSD-3-Clause AND MIT |
| Rust | brotli-decompressor | 5.0.3 | BSD-3-Clause/MIT |
| Rust | bs58 | 0.5.1 | MIT/Apache-2.0 |
| Rust | bumpalo | 3.20.3 | MIT OR Apache-2.0 |
| Rust | bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | byteorder | 1.5.1 | Unlicense OR MIT |
| Rust | byteorder | 1.5.0 | Unlicense OR MIT |
| Rust | bytes | 1.12.1 | MIT |
| Rust | cairo-rs | 0.18.5 | MIT |
| Rust | cairo-sys-rs | 0.18.2 | MIT |
| Rust | calamine | 0.40.0 | MIT |
| Rust | camino | 1.2.5 | MIT OR Apache-2.0 |
| Rust | cargo-platform | 0.1.9 | MIT OR Apache-2.0 |
| Rust | cargo_metadata | 0.19.2 | MIT |
| Rust | cargo_toml | 0.22.3 | Apache-2.0 OR MIT |
| Rust | cc | 1.4.5 | MIT OR Apache-2.0 |
| Rust | cesu8 | 1.1.0 | Apache-2.0/MIT |
| Rust | cexpr | 0.6.0 | Apache-2.0/MIT |
| Rust | cfb | 0.17.0 | MIT |
| Rust | cfb | 0.7.3 | MIT |
| Rust | cfg-expr | 0.15.8 | MIT OR Apache-2.0 |
| Rust | cfg-if | 1.0.4 | MIT OR Apache-2.0 |
| Rust | cfg_aliases | 0.2.2 | MIT |
| Rust | chacha20 | 0.10.2 | MIT OR Apache-2.0 |
| Rust | chrono | 0.4.45 | MIT OR Apache-2.0 |
| Rust | clang-sys | 1.9.1 | Apache-2.0 |
| Rust | codepage | 0.1.3 | Apache-2.0 OR MIT |
| Rust | combine | 4.6.8 | MIT |
| Rust | constant_time_eq | 0.6.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| Rust | cookie | 0.18.3 | MIT OR Apache-2.0 |
| Rust | core-foundation | 0.10.1 | MIT OR Apache-2.0 |
| Rust | core-foundation-sys | 0.8.7 | MIT OR Apache-2.0 |
| Rust | core-graphics | 0.25.0 | MIT OR Apache-2.0 |
| Rust | core-graphics-types | 0.2.0 | MIT OR Apache-2.0 |
| Rust | core_detect | 1.0.0 | MIT/Apache-2.0 |
| Rust | cpufeatures | 0.2.17 | MIT OR Apache-2.0 |
| Rust | cpufeatures | 0.3.1 | MIT OR Apache-2.0 |
| Rust | crc32fast | 1.5.6 | MIT OR Apache-2.0 |
| Rust | crc32fast | 1.5.2 | MIT OR Apache-2.0 |
| Rust | crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 |
| Rust | crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 |
| Rust | crypto-common | 0.1.7 | MIT OR Apache-2.0 |
| Rust | cssparser | 0.36.0 | MPL-2.0 |
| Rust | cssparser-macros | 0.6.1 | MPL-2.0 |
| Rust | csv | 1.4.0 | Unlicense/MIT |
| Rust | csv-core | 0.1.13 | Unlicense/MIT |
| Rust | ctor | 0.8.0 | Apache-2.0 OR MIT |
| Rust | ctor-proc-macro | 0.0.7 | Apache-2.0 OR MIT |
| Rust | darling | 0.24.1 | MIT |
| Rust | darling_core | 0.24.1 | MIT |
| Rust | darling_macro | 0.24.1 | MIT |
| Rust | dbus | 0.9.12 | Apache-2.0/MIT |
| Rust | debug_unsafe | 0.1.4 | MIT OR Apache-2.0 |
| Rust | defmt | 1.1.1 | MIT OR Apache-2.0 |
| Rust | defmt-macros | 1.1.1 | MIT OR Apache-2.0 |
| Rust | defmt-parser | 1.0.0 | MIT OR Apache-2.0 |
| Rust | deranged | 0.5.8 | MIT OR Apache-2.0 |
| Rust | derive_more | 2.1.1 | MIT |
| Rust | derive_more-impl | 2.1.1 | MIT |
| Rust | digest | 0.10.7 | MIT OR Apache-2.0 |
| Rust | dirs | 6.0.0 | MIT OR Apache-2.0 |
| Rust | dirs-sys | 0.5.0 | MIT OR Apache-2.0 |
| Rust | dispatch2 | 0.3.1 | Zlib OR Apache-2.0 OR MIT |
| Rust | displaydoc | 0.2.7 | MIT OR Apache-2.0 |
| Rust | dlopen2 | 0.8.2 | MIT |
| Rust | dlopen2_derive | 0.4.3 | MIT |
| Rust | dom_query | 0.27.0 | MIT |
| Rust | dpi | 0.1.2 | Apache-2.0 AND MIT |
| Rust | dtoa | 1.0.11 | MIT OR Apache-2.0 |
| Rust | dtoa-short | 0.3.5 | MPL-2.0 |
| Rust | dtor | 0.3.0 | Apache-2.0 OR MIT |
| Rust | dtor-proc-macro | 0.0.6 | Apache-2.0 OR MIT |
| Rust | dunce | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| Rust | dyn-clone | 1.0.20 | MIT OR Apache-2.0 |
| Rust | either | 1.19.0 | MIT OR Apache-2.0 |
| Rust | embed-resource | 3.0.11 | MIT |
| Rust | embed_plist | 1.2.2 | MIT OR Apache-2.0 |
| Rust | encoding_rs | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| Rust | env_filter | 0.1.4 | MIT OR Apache-2.0 |
| Rust | eqsolver | 0.4.2 | MIT OR Apache-2.0 |
| Rust | equivalent | 1.0.3 | Apache-2.0 OR MIT |
| Rust | equivalent | 1.0.2 | Apache-2.0 OR MIT |
| Rust | erased-serde | 0.4.10 | MIT OR Apache-2.0 |
| Rust | fast-float2 | 0.2.4 | MIT OR Apache-2.0 |
| Rust | fastrand | 2.5.0 | Apache-2.0 OR MIT |
| Rust | fdeflate | 0.3.7 | MIT OR Apache-2.0 |
| Rust | fern | 0.7.1 | MIT |
| Rust | field-offset | 0.3.6 | MIT OR Apache-2.0 |
| Rust | find-msvc-tools | 0.1.12 | MIT OR Apache-2.0 |
| Rust | flate2 | 1.1.11 | MIT OR Apache-2.0 |
| Rust | flate2 | 1.1.10 | MIT OR Apache-2.0 |
| Rust | fnv | 1.0.7 | Apache-2.0 / MIT |
| Rust | foldhash | 0.2.0 | Zlib |
| Rust | foreign-types | 0.5.0 | MIT/Apache-2.0 |
| Rust | foreign-types-macros | 0.2.4 | MIT/Apache-2.0 |
| Rust | foreign-types-shared | 0.3.1 | MIT/Apache-2.0 |
| Rust | form_urlencoded | 1.2.3 | MIT OR Apache-2.0 |
| Rust | futures-channel | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-core | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-executor | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-io | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-macro | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-sink | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-task | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-util | 0.3.34 | MIT OR Apache-2.0 |
| Rust | gdk | 0.18.2 | MIT |
| Rust | gdk-pixbuf | 0.18.5 | MIT |
| Rust | gdk-pixbuf-sys | 0.18.0 | MIT |
| Rust | gdk-sys | 0.18.2 | MIT |
| Rust | gdkwayland-sys | 0.18.2 | MIT |
| Rust | gdkx11 | 0.18.2 | MIT |
| Rust | gdkx11-sys | 0.18.2 | MIT |
| Rust | generic-array | 0.14.7 | MIT |
| Rust | getrandom | 0.2.17 | MIT OR Apache-2.0 |
| Rust | getrandom | 0.4.3 | MIT OR Apache-2.0 |
| Rust | getrandom | 0.3.4 | MIT OR Apache-2.0 |
| Rust | gio | 0.18.4 | MIT |
| Rust | gio-sys | 0.18.1 | MIT |
| Rust | glam | 0.30.10 | MIT OR Apache-2.0 |
| Rust | glam | 0.31.1 | MIT OR Apache-2.0 |
| Rust | glam | 0.32.1 | MIT OR Apache-2.0 |
| Rust | glam | 0.33.12 | MIT OR Apache-2.0 |
| Rust | glib | 0.18.5 | MIT |
| Rust | glib-macros | 0.18.5 | MIT |
| Rust | glib-sys | 0.18.1 | MIT |
| Rust | glob | 0.3.4 | MIT OR Apache-2.0 |
| Rust | gobject-sys | 0.18.0 | MIT |
| Rust | gtk | 0.18.2 | MIT |
| Rust | gtk-sys | 0.18.2 | MIT |
| Rust | gtk3-macros | 0.18.2 | MIT |
| Rust | hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| Rust | hashbrown | 0.12.3 | MIT OR Apache-2.0 |
| Rust | hashbrown | 0.17.1 | MIT OR Apache-2.0 |
| Rust | heck | 0.4.1 | MIT OR Apache-2.0 |
| Rust | heck | 0.5.0 | MIT OR Apache-2.0 |
| Rust | hex | 0.4.3 | MIT OR Apache-2.0 |
| Rust | html5ever | 0.38.0 | MIT OR Apache-2.0 |
| Rust | http | 1.5.0 | MIT OR Apache-2.0 |
| Rust | http-body | 1.1.0 | MIT |
| Rust | http-body-util | 0.1.5 | MIT |
| Rust | httparse | 1.10.1 | MIT OR Apache-2.0 |
| Rust | hyper | 1.11.1 | MIT |
| Rust | hyper-util | 0.1.20 | MIT |
| Rust | iana-time-zone | 0.1.65 | MIT OR Apache-2.0 |
| Rust | iana-time-zone-haiku | 0.1.2 | MIT OR Apache-2.0 |
| Rust | ico | 0.5.0 | MIT |
| Rust | icu_collections | 2.3.0 | Unicode-3.0 |
| Rust | icu_locale_core | 2.3.0 | Unicode-3.0 |
| Rust | icu_normalizer | 2.3.0 | Unicode-3.0 |
| Rust | icu_normalizer_data | 2.3.0 | Unicode-3.0 |
| Rust | icu_properties | 2.3.0 | Unicode-3.0 |
| Rust | icu_properties_data | 2.3.0 | Unicode-3.0 |
| Rust | icu_provider | 2.3.1 | Unicode-3.0 |
| Rust | ident_case | 1.0.1 | MIT/Apache-2.0 |
| Rust | idna | 1.1.0 | MIT OR Apache-2.0 |
| Rust | idna_adapter | 1.2.2 | Apache-2.0 OR MIT |
| Rust | indexmap | 2.15.0 | Apache-2.0 OR MIT |
| Rust | indexmap | 1.9.3 | Apache-2.0 OR MIT |
| Rust | indexmap | 2.14.2 | Apache-2.0 OR MIT |
| Rust | infer | 0.19.0 | MIT |
| Rust | ipnet | 2.12.2 | MIT OR Apache-2.0 |
| Rust | itertools | 0.13.0 | MIT OR Apache-2.0 |
| Rust | itoa | 1.0.18 | MIT OR Apache-2.0 |
| Rust | javascriptcore-rs | 1.1.2 | MIT |
| Rust | javascriptcore-rs-sys | 1.1.1 | MIT |
| Rust | jiff | 0.2.37 | Unlicense OR MIT |
| Rust | jiff-core | 0.1.1 | Unlicense OR MIT |
| Rust | jiff-static | 0.2.37 | Unlicense OR MIT |
| Rust | jiff-tzdb | 0.1.8 | Unlicense OR MIT |
| Rust | jiff-tzdb-platform | 0.1.3 | Unlicense OR MIT |
| Rust | jni | 0.21.1 | MIT/Apache-2.0 |
| Rust | jni-sys | 0.3.1 | MIT OR Apache-2.0 |
| Rust | jni-sys | 0.4.1 | MIT OR Apache-2.0 |
| Rust | jni-sys-macros | 0.4.1 | MIT OR Apache-2.0 |
| Rust | js-sys | 0.3.107 | MIT OR Apache-2.0 |
| Rust | js-sys | 0.3.105 | MIT OR Apache-2.0 |
| Rust | json-patch | 3.0.1 | MIT/Apache-2.0 |
| Rust | jsonptr | 0.6.3 | MIT OR Apache-2.0 |
| Rust | keyboard-types | 0.7.0 | MIT OR Apache-2.0 |
| Rust | libappindicator | 0.9.0 | Apache-2.0 OR MIT |
| Rust | libappindicator-sys | 0.9.0 | Apache-2.0 OR MIT |
| Rust | libc | 0.2.189 | MIT OR Apache-2.0 |
| Rust | libdbus-sys | 0.2.7 | Apache-2.0/MIT |
| Rust | libloading | 0.8.9 | ISC |
| Rust | libloading | 0.7.4 | ISC |
| Rust | libm | 0.2.16 | MIT |
| Rust | libredox | 0.1.24 | MIT |
| Rust | libsqlite3-sys | 0.41.0 | MIT |
| Rust | litemap | 0.8.3 | Unicode-3.0 |
| Rust | lock_api | 0.4.14 | MIT OR Apache-2.0 |
| Rust | log | 0.4.34 | MIT OR Apache-2.0 |
| Rust | markup5ever | 0.38.0 | MIT OR Apache-2.0 |
| Rust | matrixmultiply | 0.3.11 | MIT/Apache-2.0 |
| Rust | memchr | 2.8.3 | Unlicense OR MIT |
| Rust | memoffset | 0.9.1 | MIT |
| Rust | mime | 0.3.17 | MIT OR Apache-2.0 |
| Rust | minimal-lexical | 0.2.1 | MIT/Apache-2.0 |
| Rust | miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| Rust | miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| Rust | mio | 1.2.3 | MIT |
| Rust | muda | 0.19.3 | Apache-2.0 OR MIT |
| Rust | multiversion_no_op | 1.0.0 | Apache-2.0 OR MIT |
| Rust | nalgebra | 0.33.3 | Apache-2.0 |
| Rust | nalgebra | 0.35.0 | Apache-2.0 |
| Rust | nalgebra-macros | 0.3.0 | Apache-2.0 |
| Rust | ndarray | 0.17.2 | MIT OR Apache-2.0 |
| Rust | ndk | 0.9.0 | MIT OR Apache-2.0 |
| Rust | ndk-sys | 0.6.0+11769913 | MIT OR Apache-2.0 |
| Rust | new_debug_unreachable | 1.0.6 | MIT |
| Rust | nix | 0.32.0 | MIT |
| Rust | nom | 7.1.3 | MIT |
| Rust | normality | 3.1.1 | MIT |
| Rust | num-bigint | 0.4.8 | MIT OR Apache-2.0 |
| Rust | num-complex | 0.4.6 | MIT OR Apache-2.0 |
| Rust | num-conv | 0.2.2 | MIT OR Apache-2.0 |
| Rust | num-integer | 0.1.47 | MIT OR Apache-2.0 |
| Rust | num-rational | 0.4.2 | MIT OR Apache-2.0 |
| Rust | num-traits | 0.2.19 | MIT OR Apache-2.0 |
| Rust | num_enum | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| Rust | num_enum_derive | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| Rust | num_threads | 0.1.7 | MIT OR Apache-2.0 |
| Rust | objc2 | 0.6.4 | MIT |
| Rust | objc2-app-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-cloud-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-core-data | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-core-foundation | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-core-graphics | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-core-image | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-core-location | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-core-text | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-encode | 4.1.0 | MIT |
| Rust | objc2-exception-helper | 0.1.1 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-foundation | 0.3.2 | MIT |
| Rust | objc2-io-surface | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-quartz-core | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-ui-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-user-notifications | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | objc2-web-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | once_cell | 1.21.4 | MIT OR Apache-2.0 |
| Rust | option-ext | 0.2.0 | MPL-2.0 |
| Rust | pango | 0.18.3 | MIT |
| Rust | pango-sys | 0.18.0 | MIT |
| Rust | parking_lot | 0.12.5 | MIT OR Apache-2.0 |
| Rust | parking_lot_core | 0.9.12 | MIT OR Apache-2.0 |
| Rust | paste | 1.0.15 | MIT OR Apache-2.0 |
| Rust | percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| Rust | phf | 0.13.1 | MIT |
| Rust | phf_codegen | 0.13.1 | MIT |
| Rust | phf_generator | 0.13.1 | MIT |
| Rust | phf_macros | 0.13.1 | MIT |
| Rust | phf_shared | 0.13.1 | MIT |
| Rust | pin-project-lite | 0.2.19 | Apache-2.0 OR MIT |
| Rust | pkg-config | 0.3.34 | MIT OR Apache-2.0 |
| Rust | plist | 1.10.1 | MIT |
| Rust | png | 0.17.16 | MIT OR Apache-2.0 |
| Rust | png | 0.18.1 | MIT OR Apache-2.0 |
| Rust | portable-atomic | 1.15.0 | Apache-2.0 OR MIT |
| Rust | portable-atomic-util | 0.2.8 | Apache-2.0 OR MIT |
| Rust | potential_utf | 0.1.6 | Unicode-3.0 |
| Rust | powerfmt | 0.2.0 | MIT OR Apache-2.0 |
| Rust | ppv-lite86 | 0.2.21 | MIT OR Apache-2.0 |
| Rust | precomputed-hash | 0.1.1 | MIT |
| Rust | proc-macro-crate | 1.3.1 | MIT OR Apache-2.0 |
| Rust | proc-macro-crate | 2.0.2 | MIT OR Apache-2.0 |
| Rust | proc-macro-crate | 3.5.0 | MIT OR Apache-2.0 |
| Rust | proc-macro-error | 1.0.4 | MIT OR Apache-2.0 |
| Rust | proc-macro-error-attr | 1.0.4 | MIT OR Apache-2.0 |
| Rust | proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| Rust | quick-xml | 0.42.0 | MIT |
| Rust | quote | 1.0.47 | MIT OR Apache-2.0 |
| Rust | r-efi | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| Rust | r-efi | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| Rust | rand | 0.8.8 | MIT OR Apache-2.0 |
| Rust | rand | 0.10.4 | MIT OR Apache-2.0 |
| Rust | rand_chacha | 0.3.1 | MIT OR Apache-2.0 |
| Rust | rand_core | 0.6.4 | MIT OR Apache-2.0 |
| Rust | rand_core | 0.10.1 | MIT OR Apache-2.0 |
| Rust | rand_distr | 0.4.3 | MIT OR Apache-2.0 |
| Rust | rand_distr | 0.6.0 | MIT OR Apache-2.0 |
| Rust | raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| Rust | rawpointer | 0.2.1 | MIT/Apache-2.0 |
| Rust | redox_syscall | 0.5.18 | MIT |
| Rust | redox_users | 0.5.2 | MIT |
| Rust | ref-cast | 1.0.27 | MIT OR Apache-2.0 |
| Rust | ref-cast-impl | 1.0.27 | MIT OR Apache-2.0 |
| Rust | regex | 1.13.2 | MIT OR Apache-2.0 |
| Rust | regex | 1.13.1 | MIT OR Apache-2.0 |
| Rust | regex-automata | 0.4.19 | MIT OR Apache-2.0 |
| Rust | regex-automata | 0.4.18 | MIT OR Apache-2.0 |
| Rust | regex-syntax | 0.8.12 | MIT OR Apache-2.0 |
| Rust | regex-syntax | 0.8.11 | MIT OR Apache-2.0 |
| Rust | reqwest | 0.13.5 | MIT OR Apache-2.0 |
| Rust | rfd | 0.16.0 | MIT |
| Rust | rustc-hash | 2.1.3 | Apache-2.0 OR MIT |
| Rust | rustc_version | 0.4.1 | MIT OR Apache-2.0 |
| Rust | rustversion | 1.0.23 | MIT OR Apache-2.0 |
| Rust | ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 |
| Rust | safe_arch | 0.7.4 | Zlib OR Apache-2.0 OR MIT |
| Rust | safe_arch | 1.2.0 | Zlib OR Apache-2.0 OR MIT |
| Rust | same-file | 1.0.6 | Unlicense/MIT |
| Rust | schemars | 0.8.22 | MIT |
| Rust | schemars | 0.9.0 | MIT |
| Rust | schemars | 1.2.2 | MIT |
| Rust | schemars_derive | 0.8.22 | MIT |
| Rust | scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| Rust | selectors | 0.36.1 | MPL-2.0 |
| Rust | semver | 1.0.28 | MIT OR Apache-2.0 |
| Rust | serde | 1.0.230 | MIT OR Apache-2.0 |
| Rust | serde-untagged | 0.1.9 | MIT OR Apache-2.0 |
| Rust | serde_core | 1.0.230 | MIT OR Apache-2.0 |
| Rust | serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| Rust | serde_derive_internals | 0.29.1 | MIT OR Apache-2.0 |
| Rust | serde_json | 1.0.157 | MIT OR Apache-2.0 |
| Rust | serde_repr | 0.1.21 | MIT OR Apache-2.0 |
| Rust | serde_spanned | 0.6.9 | MIT OR Apache-2.0 |
| Rust | serde_spanned | 1.1.1 | MIT OR Apache-2.0 |
| Rust | serde_with | 3.23.0 | MIT OR Apache-2.0 |
| Rust | serde_with_macros | 3.23.0 | MIT OR Apache-2.0 |
| Rust | serialize-to-javascript | 0.1.2 | MIT OR Apache-2.0 |
| Rust | serialize-to-javascript-impl | 0.1.2 | MIT OR Apache-2.0 |
| Rust | servo_arc | 0.4.3 | MIT OR Apache-2.0 |
| Rust | sha2 | 0.10.9 | MIT OR Apache-2.0 |
| Rust | shlex | 1.3.0 | MIT OR Apache-2.0 |
| Rust | shlex | 2.0.1 | MIT OR Apache-2.0 |
| Rust | simba | 0.9.1 | Apache-2.0 |
| Rust | simba | 0.10.2 | Apache-2.0 |
| Rust | simd-adler32 | 0.3.10 | MIT |
| Rust | simdutf8 | 0.1.5 | MIT OR Apache-2.0 |
| Rust | siphasher | 1.0.3 | MIT/Apache-2.0 |
| Rust | slab | 0.4.12 | MIT |
| Rust | smallvec | 1.16.1 | MIT OR Apache-2.0 |
| Rust | socket2 | 0.6.5 | MIT OR Apache-2.0 |
| Rust | softbuffer | 0.4.8 | MIT OR Apache-2.0 |
| Rust | soup3 | 0.5.0 | MIT |
| Rust | soup3-sys | 0.5.0 | MIT |
| Rust | stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 |
| Rust | statrs | 0.18.0 | MIT |
| Rust | string_cache | 0.9.0 | MIT OR Apache-2.0 |
| Rust | string_cache_codegen | 0.6.1 | MIT OR Apache-2.0 |
| Rust | strsim | 0.11.1 | MIT |
| Rust | swift-rs | 1.0.8 | MIT OR Apache-2.0 |
| Rust | syn | 2.0.119 | MIT OR Apache-2.0 |
| Rust | syn | 3.0.5 | MIT OR Apache-2.0 |
| Rust | syn | 1.0.109 | MIT OR Apache-2.0 |
| Rust | sync_wrapper | 1.0.2 | Apache-2.0 |
| Rust | synstructure | 0.13.2 | MIT |
| Rust | system-deps | 6.2.2 | MIT OR Apache-2.0 |
| Rust | tao | 0.35.3 | Apache-2.0 |
| Rust | tao-macros | 0.1.4 | MIT OR Apache-2.0 |
| Rust | target-lexicon | 0.12.16 | Apache-2.0 WITH LLVM-exception |
| Rust | tauri | 2.11.5 | Apache-2.0 OR MIT |
| Rust | tauri-build | 2.6.3 | Apache-2.0 OR MIT |
| Rust | tauri-codegen | 2.6.3 | Apache-2.0 OR MIT |
| Rust | tauri-macros | 2.6.3 | Apache-2.0 OR MIT |
| Rust | tauri-plugin | 2.6.3 | Apache-2.0 OR MIT |
| Rust | tauri-plugin-dialog | 2.7.3 | Apache-2.0 OR MIT |
| Rust | tauri-plugin-fs | 2.5.2 | Apache-2.0 OR MIT |
| Rust | tauri-plugin-log | 2.9.1 | Apache-2.0 OR MIT |
| Rust | tauri-runtime | 2.11.3 | Apache-2.0 OR MIT |
| Rust | tauri-runtime-wry | 2.11.4 | Apache-2.0 OR MIT |
| Rust | tauri-utils | 2.9.3 | Apache-2.0 OR MIT |
| Rust | tauri-winres | 0.3.6 | MIT |
| Rust | tendril | 0.5.1 | MIT OR Apache-2.0 |
| Rust | thiserror | 2.0.21 | MIT OR Apache-2.0 |
| Rust | thiserror | 1.0.69 | MIT OR Apache-2.0 |
| Rust | thiserror | 2.0.20 | MIT OR Apache-2.0 |
| Rust | thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| Rust | thiserror-impl | 1.0.69 | MIT OR Apache-2.0 |
| Rust | thiserror-impl | 2.0.20 | MIT OR Apache-2.0 |
| Rust | time | 0.3.55 | MIT OR Apache-2.0 |
| Rust | time-core | 0.1.9 | MIT OR Apache-2.0 |
| Rust | time-macros | 0.2.32 | MIT OR Apache-2.0 |
| Rust | tinystr | 0.8.4 | Unicode-3.0 |
| Rust | tinyvec | 1.13.2 | Zlib OR Apache-2.0 OR MIT |
| Rust | tinyvec_macros | 0.1.1 | MIT OR Apache-2.0 OR Zlib |
| Rust | tokio | 1.53.3 | MIT |
| Rust | tokio-util | 0.7.19 | MIT |
| Rust | toml | 0.8.2 | MIT OR Apache-2.0 |
| Rust | toml | 0.9.12+spec-1.1.0 | MIT OR Apache-2.0 |
| Rust | toml | 1.1.6+spec-1.1.0 | MIT OR Apache-2.0 |
| Rust | toml_datetime | 0.6.3 | MIT OR Apache-2.0 |
| Rust | toml_datetime | 0.7.5+spec-1.1.0 | MIT OR Apache-2.0 |
| Rust | toml_datetime | 1.1.1+spec-1.1.0 | MIT OR Apache-2.0 |
| Rust | toml_edit | 0.19.15 | MIT OR Apache-2.0 |
| Rust | toml_edit | 0.20.2 | MIT OR Apache-2.0 |
| Rust | toml_edit | 0.25.15+spec-1.1.0 | MIT OR Apache-2.0 |
| Rust | toml_parser | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| Rust | toml_writer | 1.1.2+spec-1.1.0 | MIT OR Apache-2.0 |
| Rust | tower | 0.5.3 | MIT |
| Rust | tower-http | 0.6.11 | MIT |
| Rust | tower-layer | 0.3.3 | MIT |
| Rust | tower-service | 0.3.3 | MIT |
| Rust | tracing | 0.1.44 | MIT |
| Rust | tracing-core | 0.1.36 | MIT |
| Rust | tray-icon | 0.24.2 | MIT OR Apache-2.0 |
| Rust | try-lock | 0.2.5 | MIT |
| Rust | typed-path | 0.13.0 | MIT OR Apache-2.0 |
| Rust | typeid | 1.0.3 | MIT OR Apache-2.0 |
| Rust | typenum | 1.20.1 | MIT OR Apache-2.0 |
| Rust | unic-char-property | 0.9.0 | MIT/Apache-2.0 |
| Rust | unic-char-range | 0.9.0 | MIT/Apache-2.0 |
| Rust | unic-common | 0.9.0 | MIT/Apache-2.0 |
| Rust | unic-ucd-ident | 0.9.0 | MIT/Apache-2.0 |
| Rust | unic-ucd-version | 0.9.0 | MIT/Apache-2.0 |
| Rust | unicode-ident | 1.0.24 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| Rust | unicode-segmentation | 1.13.3 | MIT OR Apache-2.0 |
| Rust | url | 2.5.9 | MIT OR Apache-2.0 |
| Rust | urlpattern | 0.3.0 | MIT |
| Rust | utf8_iter | 1.0.4 | Apache-2.0 OR MIT |
| Rust | uuid | 1.26.1 | Apache-2.0 OR MIT |
| Rust | vcpkg | 0.2.15 | MIT/Apache-2.0 |
| Rust | version-compare | 0.2.1 | MIT |
| Rust | version_check | 0.9.5 | MIT/Apache-2.0 |
| Rust | vswhom | 0.1.0 | MIT |
| Rust | vswhom-sys | 0.1.3 | MIT |
| Rust | walkdir | 2.5.0 | Unlicense/MIT |
| Rust | want | 0.3.1 | MIT |
| Rust | wasi | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Rust | wasip2 | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Rust | wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 |
| Rust | wasm-bindgen | 0.2.128 | MIT OR Apache-2.0 |
| Rust | wasm-bindgen-futures | 0.4.78 | MIT OR Apache-2.0 |
| Rust | wasm-bindgen-macro | 0.2.130 | MIT OR Apache-2.0 |
| Rust | wasm-bindgen-macro | 0.2.128 | MIT OR Apache-2.0 |
| Rust | wasm-bindgen-macro-support | 0.2.130 | MIT OR Apache-2.0 |
| Rust | wasm-bindgen-macro-support | 0.2.128 | MIT OR Apache-2.0 |
| Rust | wasm-bindgen-shared | 0.2.130 | MIT OR Apache-2.0 |
| Rust | wasm-bindgen-shared | 0.2.128 | MIT OR Apache-2.0 |
| Rust | wasm-streams | 0.5.0 | MIT OR Apache-2.0 |
| Rust | web-sys | 0.3.105 | MIT OR Apache-2.0 |
| Rust | web-time | 1.1.0 | MIT OR Apache-2.0 |
| Rust | web_atoms | 0.2.6 | MIT OR Apache-2.0 |
| Rust | webkit2gtk | 2.0.2 | MIT |
| Rust | webkit2gtk-sys | 2.0.2 | MIT |
| Rust | webview2-com | 0.38.2 | MIT |
| Rust | webview2-com-macros | 0.8.1 | MIT |
| Rust | webview2-com-sys | 0.38.2 | MIT |
| Rust | wide | 0.7.33 | Zlib OR Apache-2.0 OR MIT |
| Rust | wide | 1.7.1 | Zlib OR Apache-2.0 OR MIT |
| Rust | winapi | 0.3.9 | MIT/Apache-2.0 |
| Rust | winapi-i686-pc-windows-gnu | 0.4.0 | MIT/Apache-2.0 |
| Rust | winapi-util | 0.1.11 | Unlicense OR MIT |
| Rust | winapi-x86_64-pc-windows-gnu | 0.4.0 | MIT/Apache-2.0 |
| Rust | window-vibrancy | 0.6.0 | Apache-2.0 OR MIT |
| Rust | windows | 0.61.3 | MIT OR Apache-2.0 |
| Rust | windows-collections | 0.2.0 | MIT OR Apache-2.0 |
| Rust | windows-core | 0.62.2 | MIT OR Apache-2.0 |
| Rust | windows-core | 0.61.2 | MIT OR Apache-2.0 |
| Rust | windows-future | 0.2.1 | MIT OR Apache-2.0 |
| Rust | windows-implement | 0.60.2 | MIT OR Apache-2.0 |
| Rust | windows-interface | 0.59.3 | MIT OR Apache-2.0 |
| Rust | windows-link | 0.2.1 | MIT OR Apache-2.0 |
| Rust | windows-link | 0.1.3 | MIT OR Apache-2.0 |
| Rust | windows-numerics | 0.2.0 | MIT OR Apache-2.0 |
| Rust | windows-result | 0.4.1 | MIT OR Apache-2.0 |
| Rust | windows-result | 0.3.4 | MIT OR Apache-2.0 |
| Rust | windows-strings | 0.5.1 | MIT OR Apache-2.0 |
| Rust | windows-strings | 0.4.2 | MIT OR Apache-2.0 |
| Rust | windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| Rust | windows-sys | 0.45.0 | MIT OR Apache-2.0 |
| Rust | windows-sys | 0.59.0 | MIT OR Apache-2.0 |
| Rust | windows-sys | 0.60.2 | MIT OR Apache-2.0 |
| Rust | windows-targets | 0.42.2 | MIT OR Apache-2.0 |
| Rust | windows-targets | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows-targets | 0.53.5 | MIT OR Apache-2.0 |
| Rust | windows-threading | 0.1.0 | MIT OR Apache-2.0 |
| Rust | windows-version | 0.1.7 | MIT OR Apache-2.0 |
| Rust | windows_aarch64_gnullvm | 0.42.2 | MIT OR Apache-2.0 |
| Rust | windows_aarch64_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows_aarch64_gnullvm | 0.53.1 | MIT OR Apache-2.0 |
| Rust | windows_aarch64_msvc | 0.42.2 | MIT OR Apache-2.0 |
| Rust | windows_aarch64_msvc | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows_aarch64_msvc | 0.53.1 | MIT OR Apache-2.0 |
| Rust | windows_i686_gnu | 0.42.2 | MIT OR Apache-2.0 |
| Rust | windows_i686_gnu | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows_i686_gnu | 0.53.1 | MIT OR Apache-2.0 |
| Rust | windows_i686_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows_i686_gnullvm | 0.53.1 | MIT OR Apache-2.0 |
| Rust | windows_i686_msvc | 0.42.2 | MIT OR Apache-2.0 |
| Rust | windows_i686_msvc | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows_i686_msvc | 0.53.1 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_gnu | 0.42.2 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_gnu | 0.53.1 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_gnullvm | 0.42.2 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_gnullvm | 0.53.1 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_msvc | 0.42.2 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 |
| Rust | windows_x86_64_msvc | 0.53.1 | MIT OR Apache-2.0 |
| Rust | winnow | 0.5.40 | MIT |
| Rust | winnow | 0.7.15 | MIT |
| Rust | winnow | 1.0.4 | MIT |
| Rust | winreg | 0.55.0 | MIT |
| Rust | wit-bindgen | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Rust | writeable | 0.6.4 | Unicode-3.0 |
| Rust | wry | 0.55.1 | Apache-2.0 OR MIT |
| Rust | x11 | 2.21.0 | MIT |
| Rust | x11-dl | 2.21.0 | MIT |
| Rust | xsf | 0.5.1+0.2.1 | BSD-3-Clause |
| Rust | yoke | 0.8.3 | Unicode-3.0 |
| Rust | yoke-derive | 0.8.2 | Unicode-3.0 |
| Rust | zerocopy | 0.8.63 | BSD-2-Clause OR Apache-2.0 OR MIT |
| Rust | zerocopy-derive | 0.8.63 | BSD-2-Clause OR Apache-2.0 OR MIT |
| Rust | zerofrom | 0.1.8 | Unicode-3.0 |
| Rust | zerofrom-derive | 0.1.7 | Unicode-3.0 |
| Rust | zeroize | 1.9.2 | Apache-2.0 OR MIT |
| Rust | zeroize_derive | 1.5.0 | Apache-2.0 OR MIT |
| Rust | zerotrie | 0.2.5 | Unicode-3.0 |
| Rust | zerovec | 0.11.8 | Unicode-3.0 |
| Rust | zerovec-derive | 0.11.6 | Unicode-3.0 |
| Rust | zip | 9.9.0 | MIT |
| Rust | zlib-rs | 0.6.9 | Zlib |
| Rust | zlib-rs | 0.6.7 | Zlib |
| Rust | zmij | 1.0.23 | MIT |
| Rust | zopfli | 0.8.4 | Apache-2.0 |
| npm | @alloc/quick-lru | 5.3.0 | MIT |
| npm | @babel/runtime | 7.29.14 | MIT |
| npm | @fast-csv/format | 4.3.5 | MIT |
| npm | @fast-csv/parse | 4.3.6 | MIT |
| npm | @isaacs/nonrecursive-glob-match | 1.1.0 | BlueOak-1.0.0 |
| npm | @jridgewell/gen-mapping | 0.3.13 | MIT |
| npm | @jridgewell/remapping | 2.3.5 | MIT |
| npm | @jridgewell/resolve-uri | 3.1.2 | MIT |
| npm | @jridgewell/sourcemap-codec | 1.6.0 | MIT |
| npm | @jridgewell/trace-mapping | 0.3.31 | MIT |
| npm | @oxc-project/types | 0.156.0 | MIT |
| npm | @rolldown/binding-darwin-arm64 | 1.2.18 | MIT |
| npm | @rolldown/pluginutils | 1.0.1 | MIT |
| npm | @tailwindcss/node | 4.3.3 | MIT |
| npm | @tailwindcss/oxide | 4.3.3 | MIT |
| npm | @tailwindcss/oxide-darwin-arm64 | 4.3.3 | MIT |
| npm | @tailwindcss/postcss | 4.3.3 | MIT |
| npm | @tailwindcss/vite | 4.3.3 | MIT |
| npm | @tauri-apps/api | 2.11.1 | Apache-2.0 OR MIT |
| npm | @tauri-apps/plugin-dialog | 2.7.3 | MIT OR Apache-2.0 |
| npm | @tauri-apps/plugin-fs | 2.5.2 | MIT OR Apache-2.0 |
| npm | @types/node | 26.6.6 | MIT |
| npm | @types/node | 24.13.4 | MIT |
| npm | @types/node | 14.18.63 | MIT |
| npm | @types/pako | 2.0.4 | MIT |
| npm | @types/raf | 3.4.3 | MIT |
| npm | @types/react | 19.3.0 | MIT |
| npm | @types/trusted-types | 2.0.7 | MIT |
| npm | archiver | 5.3.2 | MIT |
| npm | archiver-utils | 2.1.0 | MIT |
| npm | archiver-utils | 3.0.4 | MIT |
| npm | array-buffer-byte-length | 1.0.2 | MIT |
| npm | arraybuffer.prototype.slice | 1.0.4 | MIT |
| npm | async | 3.2.6 | MIT |
| npm | async-function | 1.0.0 | MIT |
| npm | autoprefixer | 10.6.0 | MIT |
| npm | available-typed-arrays | 1.0.7 | MIT |
| npm | balanced-match | 4.0.4 | MIT |
| npm | base64-arraybuffer | 1.0.2 | MIT |
| npm | base64-js | 1.5.1 | MIT |
| npm | baseline-browser-mapping | 2.11.23 | Apache-2.0 |
| npm | big-integer | 1.6.52 | Unlicense |
| npm | binary | 0.3.0 | MIT |
| npm | bl | 4.1.0 | MIT |
| npm | bluebird | 3.4.7 | MIT |
| npm | brace-expansion | 5.0.12 | MIT |
| npm | browserslist | 4.28.9 | MIT |
| npm | buffer | 5.7.1 | MIT |
| npm | buffer-crc32 | 0.2.13 | MIT |
| npm | buffer-indexof-polyfill | 1.0.2 | MIT |
| npm | buffers | 0.1.1 | MIT/X11 (per author; no license field) |
| npm | call-bind | 1.0.9 | MIT |
| npm | call-bind-apply-helpers | 1.0.2 | MIT |
| npm | call-bound | 1.0.4 | MIT |
| npm | caniuse-lite | 1.0.30001810 | CC-BY-4.0 |
| npm | canvg | 3.0.11 | MIT |
| npm | chainsaw | 0.1.0 | MIT/X11 |
| npm | compress-commons | 4.1.2 | MIT |
| npm | cookie | 1.1.1 | MIT |
| npm | core-js | 3.51.0 | MIT |
| npm | core-util-is | 1.0.3 | MIT |
| npm | crc-32 | 1.2.2 | Apache-2.0 |
| npm | crc32-stream | 4.0.3 | MIT |
| npm | css-line-break | 2.1.0 | MIT |
| npm | csstype | 3.2.3 | MIT |
| npm | data-view-buffer | 1.0.2 | MIT |
| npm | data-view-byte-length | 1.0.2 | MIT |
| npm | data-view-byte-offset | 1.0.1 | MIT |
| npm | dayjs | 1.11.23 | MIT |
| npm | define-data-property | 1.1.4 | MIT |
| npm | define-properties | 1.2.1 | MIT |
| npm | detect-libc | 2.1.2 | Apache-2.0 |
| npm | docx | 9.15.3 | MIT |
| npm | dompurify | 3.5.1 | (MPL-2.0 OR Apache-2.0) |
| npm | dunder-proto | 1.0.1 | MIT |
| npm | duplexer2 | 0.1.4 | BSD-3-Clause |
| npm | electron-to-chromium | 1.5.427 | ISC |
| npm | end-of-stream | 1.4.5 | MIT |
| npm | enhanced-resolve | 5.25.1 | MIT |
| npm | es-abstract | 1.24.2 | MIT |
| npm | es-abstract-get | 1.0.0 | MIT |
| npm | es-define-property | 1.0.1 | MIT |
| npm | es-errors | 1.3.0 | MIT |
| npm | es-object-atoms | 1.1.2 | MIT |
| npm | es-set-tostringtag | 2.1.0 | MIT |
| npm | es-to-primitive | 1.3.4 | MIT |
| npm | escalade | 3.2.0 | MIT |
| npm | exceljs | 4.4.0 | MIT |
| npm | fast-csv | 4.3.6 | MIT |
| npm | fast-png | 6.4.0 | MIT |
| npm | fdir | 6.5.0 | MIT |
| npm | fflate | 0.8.3 | MIT |
| npm | for-each | 0.3.5 | MIT |
| npm | fraction.js | 5.3.4 | MIT |
| npm | fs-constants | 1.0.0 | MIT |
| npm | fs.realpath | 1.0.0 | ISC |
| npm | fsevents | 2.3.3 | MIT |
| npm | fstream | 1.0.12 | ISC |
| npm | function-bind | 1.1.2 | MIT |
| npm | function.prototype.name | 1.2.0 | MIT |
| npm | functions-have-names | 1.2.3 | MIT |
| npm | generator-function | 2.0.1 | MIT |
| npm | get-intrinsic | 1.3.0 | MIT |
| npm | get-proto | 1.0.1 | MIT |
| npm | get-symbol-description | 1.1.0 | MIT |
| npm | glob | 7.2.3 | ISC |
| npm | globalthis | 1.0.4 | MIT |
| npm | gopd | 1.2.0 | MIT |
| npm | graceful-fs | 4.2.11 | ISC |
| npm | has-bigints | 1.1.0 | MIT |
| npm | has-property-descriptors | 1.0.2 | MIT |
| npm | has-proto | 1.2.0 | MIT |
| npm | has-symbols | 1.1.0 | MIT |
| npm | has-tostringtag | 1.0.2 | MIT |
| npm | hasown | 2.0.4 | MIT |
| npm | html2canvas | 1.4.1 | MIT |
| npm | ieee754 | 1.2.1 | BSD-3-Clause |
| npm | immediate | 3.0.6 | MIT |
| npm | inflight | 1.0.6 | ISC |
| npm | inherits | 2.0.4 | ISC |
| npm | internal-slot | 1.1.0 | MIT |
| npm | iobuffer | 5.4.0 | MIT |
| npm | is-array-buffer | 3.0.5 | MIT |
| npm | is-async-function | 2.1.1 | MIT |
| npm | is-bigint | 1.1.0 | MIT |
| npm | is-boolean-object | 1.2.2 | MIT |
| npm | is-callable | 1.2.7 | MIT |
| npm | is-data-view | 1.0.2 | MIT |
| npm | is-date-object | 1.1.0 | MIT |
| npm | is-document.all | 1.0.0 | MIT |
| npm | is-finalizationregistry | 1.1.1 | MIT |
| npm | is-generator-function | 1.1.2 | MIT |
| npm | is-map | 2.0.3 | MIT |
| npm | is-negative-zero | 2.0.3 | MIT |
| npm | is-number-object | 1.1.1 | MIT |
| npm | is-regex | 1.2.1 | MIT |
| npm | is-set | 2.0.3 | MIT |
| npm | is-shared-array-buffer | 1.0.4 | MIT |
| npm | is-string | 1.1.1 | MIT |
| npm | is-symbol | 1.1.1 | MIT |
| npm | is-typed-array | 1.1.15 | MIT |
| npm | is-weakmap | 2.0.2 | MIT |
| npm | is-weakref | 1.1.1 | MIT |
| npm | is-weakset | 2.0.4 | MIT |
| npm | isarray | 1.0.0 | MIT |
| npm | isarray | 2.0.5 | MIT |
| npm | jiti | 2.7.0 | MIT |
| npm | jspdf | 4.2.1 | MIT |
| npm | jspdf-autotable | 5.0.9 | MIT |
| npm | jszip | 3.10.2 | (MIT OR GPL-3.0-or-later) |
| npm | lazystream | 1.0.1 | MIT |
| npm | lie | 3.3.0 | MIT |
| npm | lightningcss | 1.32.0 | MPL-2.0 |
| npm | lightningcss | 1.33.0 | MPL-2.0 |
| npm | lightningcss-darwin-arm64 | 1.32.0 | MPL-2.0 |
| npm | lightningcss-darwin-arm64 | 1.33.0 | MPL-2.0 |
| npm | listenercount | 1.0.1 | ISC |
| npm | lodash.defaults | 4.2.0 | MIT |
| npm | lodash.difference | 4.5.0 | MIT |
| npm | lodash.escaperegexp | 4.1.2 | MIT |
| npm | lodash.flatten | 4.4.0 | MIT |
| npm | lodash.groupby | 4.6.0 | MIT |
| npm | lodash.isboolean | 3.0.3 | MIT |
| npm | lodash.isequal | 4.5.0 | MIT |
| npm | lodash.isfunction | 3.0.9 | MIT |
| npm | lodash.isnil | 4.0.0 | MIT |
| npm | lodash.isplainobject | 4.0.6 | MIT |
| npm | lodash.isundefined | 3.0.1 | MIT |
| npm | lodash.union | 4.6.0 | MIT |
| npm | lodash.uniq | 4.5.0 | MIT |
| npm | lucide-react | 1.45.0 | ISC |
| npm | magic-string | 0.30.21 | MIT |
| npm | math-intrinsics | 1.1.0 | MIT |
| npm | minimatch | 11.0.13 | BlueOak-1.0.0 |
| npm | minimist | 1.2.8 | MIT |
| npm | mkdirp | 0.5.6 | MIT |
| npm | nanoid | 6.0.2 | MIT |
| npm | nanoid | 3.3.20 | MIT |
| npm | node-releases | 2.0.55 | MIT |
| npm | normalize-path | 3.0.0 | MIT |
| npm | object-inspect | 1.13.4 | MIT |
| npm | object-keys | 1.1.1 | MIT |
| npm | object.assign | 4.1.7 | MIT |
| npm | once | 1.4.0 | ISC |
| npm | own-keys | 1.0.2 | MIT |
| npm | pako | 1.0.11 | (MIT AND Zlib) |
| npm | pako | 2.2.0 | (MIT AND Zlib) |
| npm | path-is-absolute | 1.0.1 | MIT |
| npm | performance-now | 2.1.0 | MIT |
| npm | picocolors | 1.1.1 | ISC |
| npm | picomatch | 4.0.7 | MIT |
| npm | possible-typed-array-names | 1.1.0 | MIT |
| npm | postcss | 8.5.32 | MIT |
| npm | postcss-value-parser | 4.2.0 | MIT |
| npm | process-nextick-args | 2.0.1 | MIT |
| npm | raf | 3.4.1 | MIT |
| npm | react | 19.3.0 | MIT |
| npm | react-dom | 19.3.0 | MIT |
| npm | react-router | 7.18.7 | MIT |
| npm | react-router-dom | 7.18.7 | MIT |
| npm | readable-stream | 3.6.2 | MIT |
| npm | readable-stream | 2.3.8 | MIT |
| npm | readdir-glob | 1.1.3 | Apache-2.0 |
| npm | reflect.getprototypeof | 1.0.10 | MIT |
| npm | regenerator-runtime | 0.13.11 | MIT |
| npm | regexp.prototype.flags | 1.5.4 | MIT |
| npm | rgbcolor | 1.0.1 | MIT OR SEE LICENSE IN FEEL-FREE.md |
| npm | rimraf | 2.7.1 | ISC |
| npm | rolldown | 1.2.18 | MIT |
| npm | safe-array-concat | 1.1.4 | MIT |
| npm | safe-buffer | 5.1.2 | MIT |
| npm | safe-buffer | 5.2.1 | MIT |
| npm | safe-push-apply | 1.0.0 | MIT |
| npm | safe-regex-test | 1.1.0 | MIT |
| npm | saxes | 5.0.1 | ISC |
| npm | scheduler | 0.28.0 | MIT |
| npm | set-cookie-parser | 2.7.3 | MIT |
| npm | set-function-length | 1.2.2 | MIT |
| npm | set-function-name | 2.0.2 | MIT |
| npm | set-proto | 1.0.0 | MIT |
| npm | setimmediate | 1.0.5 | MIT |
| npm | side-channel | 1.1.1 | MIT |
| npm | side-channel-list | 1.0.1 | MIT |
| npm | side-channel-map | 1.0.1 | MIT |
| npm | side-channel-weakmap | 1.0.2 | MIT |
| npm | source-map-js | 1.2.2 | BSD-3-Clause |
| npm | stackblur-canvas | 2.7.0 | MIT |
| npm | stop-iteration-iterator | 1.1.0 | MIT |
| npm | string.prototype.trim | 1.2.11 | MIT |
| npm | string.prototype.trimend | 1.0.10 | MIT |
| npm | string.prototype.trimstart | 1.0.8 | MIT |
| npm | string_decoder | 1.3.0 | MIT |
| npm | string_decoder | 1.1.1 | MIT |
| npm | svg-pathdata | 6.0.3 | MIT |
| npm | tailwindcss | 4.3.3 | MIT |
| npm | tapable | 2.3.3 | MIT |
| npm | tar-stream | 2.2.0 | MIT |
| npm | text-segmentation | 1.0.3 | MIT |
| npm | tinyglobby | 0.2.17 | MIT |
| npm | tmp | 0.2.7 | MIT |
| npm | traverse | 0.3.10 | MIT |
| npm | typed-array-buffer | 1.0.3 | MIT |
| npm | typed-array-byte-length | 1.0.3 | MIT |
| npm | typed-array-byte-offset | 1.0.5 | MIT |
| npm | typed-array-length | 1.0.8 | MIT |
| npm | typedarray.prototype.slice | 1.0.6 | MIT |
| npm | unbox-primitive | 1.1.0 | MIT |
| npm | undici-types | 8.9.0 | MIT |
| npm | undici-types | 7.18.2 | MIT |
| npm | unzipper | 0.10.14 | MIT |
| npm | update-browserslist-db | 1.3.3 | MIT |
| npm | util-deprecate | 1.0.2 | MIT |
| npm | utrie | 1.0.2 | MIT |
| npm | uuid | 11.1.1 | MIT |
| npm | vite | 8.3.7 | MIT |
| npm | which-boxed-primitive | 1.1.1 | MIT |
| npm | which-builtin-type | 1.2.1 | MIT |
| npm | which-collection | 1.0.2 | MIT |
| npm | which-typed-array | 1.1.24 | MIT |
| npm | wrappy | 1.0.2 | ISC |
| npm | xmlchars | 2.2.0 | MIT |
| npm | zip-stream | 4.1.1 | MIT |
| npm | zustand | 5.0.15 | MIT |

Build-only tools (not shipped): lightningcss (MPL-2.0), caniuse-lite (CC-BY-4.0), Vite, TypeScript and test tooling.
