// generated from design/tokens.json by scripts/make-tokens.py – do not edit

import SwiftUI
import UIKit

/// The design tokens of ZeroGrid. Dark is the OLED theme: black surfaces.
enum ZG {
    enum Color {
        static let ground = dynamic(light: 0xF2F4F1FF, dark: 0x000000FF)
        static let surface = dynamic(light: 0xFFFFFFFF, dark: 0x000000FF)
        static let tile = dynamic(light: 0xEEF1EEFF, dark: 0x000000FF)
        static let tileBorder = dynamic(light: 0x00000000, dark: 0x2C3A38FF)
        static let text = dynamic(light: 0x1C2420FF, dark: 0xFFFFFFFF)
        static let muted = dynamic(light: 0x647069FF, dark: 0xC8C8C8FF)
        static let line = dynamic(light: 0xDFE4E0FF, dark: 0x3A3A3AFF)
        static let accent = dynamic(light: 0x1F7A52FF, dark: 0x7FD1A6FF)
        static let onAccent = dynamic(light: 0xFFFFFFFF, dark: 0x0B1113FF)
        static let selected = dynamic(light: 0xDFF1E8FF, dark: 0x0F2A22FF)
        static let danger = dynamic(light: 0xB3261EFF, dark: 0xFF7A70FF)

        private static func dynamic(light: UInt32, dark: UInt32) -> SwiftUI.Color {
            SwiftUI.Color(UIColor { traits in
                UIColor(zgRGBA: traits.userInterfaceStyle == .dark ? dark : light)
            })
        }
    }

    enum Radius {
        static let tile: CGFloat = 12
        static let group: CGFloat = 14
        static let sheet: CGFloat = 20
    }

    enum Space {
        static let s1: CGFloat = 4
        static let s2: CGFloat = 8
        static let s3: CGFloat = 12
        static let s4: CGFloat = 16
    }

    enum FontSize {
        static let label: CGFloat = 11
        static let body: CGFloat = 14
        static let title: CGFloat = 20
    }
}

private extension UIColor {
    convenience init(zgRGBA value: UInt32) {
        self.init(
            red: CGFloat((value >> 24) & 0xFF) / 255,
            green: CGFloat((value >> 16) & 0xFF) / 255,
            blue: CGFloat((value >> 8) & 0xFF) / 255,
            alpha: CGFloat(value & 0xFF) / 255)
    }
}
