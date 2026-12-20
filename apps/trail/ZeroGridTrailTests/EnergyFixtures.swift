@testable import ZeroGridTrail

extension TourEnergyInfo {
    /// A tour energy as the core reports it with no change: a status and, if
    /// given, the numbers; everything else neutral.
    static func fixture(
        status: String = "no_model", netKcal: Double? = nil, netKj: Double? = nil, grossKcal: Double? = nil,
        sections: [Double?] = [], partial: Bool = false
    ) -> TourEnergyInfo {
        TourEnergyInfo(
            status: status, netKcal: netKcal, netKj: netKj, grossKcal: grossKcal, sections: sections,
            partial: partial, extraLoadG: nil, asksLoad: false, loadActivity: nil)
    }
}
