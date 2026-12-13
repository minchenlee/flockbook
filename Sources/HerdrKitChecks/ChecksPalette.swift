import Foundation
@testable import HerdrKit

// The command palette's matching (`Palette.swift`), the same cases as the mod's palette.test.mjs.
func checksPalette() {
    check(Palette.score("Overview", typed: "xyz") == nil, "palette: no match is nil")
    check(Palette.score("anything", typed: "") == 0 && Palette.score("anything", typed: "  ") == 0, "palette: nothing typed matches with 0")
    check((Palette.score("release notes", typed: "rn") ?? 0) > (Palette.score("turn around", typed: "rn") ?? 0), "palette: word starts over letters inside words")
    check((Palette.score("api server", typed: "api") ?? 0) > (Palette.score("a pretty idea", typed: "api") ?? 0), "palette: side by side over spread out")
    check(Palette.score("Needs you", typed: "NEEDS") != nil && Palette.score("Needs you", typed: "n y") != nil, "palette: case ignored, typed spaces skipped")
    check(Palette.matching("").map(\.id) == Palette.commands.map(\.id), "palette: nothing typed, every command in menu order")
    check(Palette.matching("over").first?.id == "overview" && Palette.matching("zzzz").isEmpty, "palette: commands by what was typed")
    check(Set(Palette.commands.map(\.id)).count == Palette.commands.count, "palette: command ids are unique")
}
