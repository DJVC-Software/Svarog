/* Le seul en-tête du SDK d'Apple que ring lit, réduit à macOS (SV-508).
 * Seulement pour `just check-cross` : l'objet produit n'est jamais lié,
 * le `cargo check` ne veut que les erreurs du Rust. */
#pragma once
#define TARGET_OS_MAC 1
#define TARGET_OS_OSX 1
#define TARGET_OS_IPHONE 0
#define TARGET_OS_IOS 0
#define TARGET_OS_SIMULATOR 0
