import XCTest
@testable import ZeroGridTrail

@MainActor
final class CallNetworkTests: XCTestCase {
    private let home = NetworkPrint(connected: true, interfaces: ["en0", "pdp_ip0"], gateways: ["192.0.2.1"])
    private let mobile = NetworkPrint(connected: true, interfaces: ["pdp_ip0"], gateways: ["198.51.100.1"])
    private let none = NetworkPrint(connected: false, interfaces: [], gateways: [])

    private var told = 0

    private func makeNetwork(at print: NetworkPrint) -> CallNetwork {
        let network = CallNetwork(restSeconds: 0.05)
        network.onChange = { self.told += 1 }
        network.saw(print)
        return network
    }

    /// Well longer than the network needs to rest.
    private func rest() async {
        try? await Task.sleep(nanoseconds: 200_000_000)
    }

    func testTheSameNetworkSaysNothing() async {
        let network = makeNetwork(at: home)
        await rest()
        XCTAssertEqual(told, 0, "where it begins is no change")
        network.saw(home)
        await rest()
        network.saw(mobile)
        network.saw(home)
        await rest()
        XCTAssertEqual(told, 0)
    }

    func testATunnelIsAnotherNetwork() async {
        let network = makeNetwork(at: home)
        network.saw(NetworkPrint(connected: true, interfaces: ["utun4"] + home.interfaces, gateways: home.gateways))
        await rest()
        XCTAssertEqual(told, 1)
        network.saw(home)
        await rest()
        XCTAssertEqual(told, 2)
    }

    func testLosingTheNetworkWaitsForTheNext() async {
        let network = makeNetwork(at: home)
        XCTAssertTrue(network.connected)
        network.saw(none)
        XCTAssertFalse(network.connected, "known at once")
        await rest()
        XCTAssertEqual(told, 0)
        network.saw(mobile)
        XCTAssertTrue(network.connected)
        await rest()
        XCTAssertEqual(told, 1)
        // The same one as before, but the connections of before are gone.
        network.saw(none)
        await rest()
        network.saw(mobile)
        await rest()
        XCTAssertEqual(told, 2)
    }

    /// The connections may be gone also if the network is back before it rests.
    func testAShortLossIsToldToo() async {
        let network = makeNetwork(at: home)
        network.saw(none)
        network.saw(home)
        XCTAssertEqual(told, 0, "not before it rests")
        await rest()
        XCTAssertEqual(told, 1)
        // Told once: what comes after it is compared as ever.
        network.saw(mobile)
        network.saw(home)
        await rest()
        XCTAssertEqual(told, 1)
    }

    func testABurstIsOneChange() async {
        let network = makeNetwork(at: home)
        network.saw(none)
        network.saw(mobile)
        network.saw(NetworkPrint(connected: true, interfaces: ["utun4", "pdp_ip0"], gateways: mobile.gateways))
        XCTAssertEqual(told, 0, "not before it rests")
        await rest()
        XCTAssertEqual(told, 1)
    }
}
