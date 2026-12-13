/// Whether lifting a finger that was held on the map still is a tap: only if nobody took the press.
struct HeldFinger {
    private(set) var liftIsTap = true

    /// A finger came down on the map.
    mutating func down() {
        liftIsTap = true
    }

    /// It was held; `taken`: the press did something.
    mutating func held(taken: Bool) {
        liftIsTap = !taken
    }
}
