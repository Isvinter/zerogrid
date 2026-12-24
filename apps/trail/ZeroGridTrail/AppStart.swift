import Foundation

/// What the app does before the map appears: open the core, install the
/// regions waiting in `Documents/Import`, hook the tiles into the map.
enum AppStart {
    /// Start arguments of the self-test (`-selftest`); without it the others are ignored.
    struct Options {
        var selftest = false
        /// `-resetData`: start without regions and database.
        var resetData = false
        /// `-importFixture <folder>`: a region package to copy to `Documents/Import` first.
        var importFixture: String?
        /// `-startZoom <zoom>`: the zoom the map starts at.
        var startZoom: Double?
        /// `-startCenter <lat>,<lon>`: where the map starts.
        var startCenter: [Double]?
        /// `-project <lat>,<lon>;<lat>,<lon>…`: places whose position on the
        /// screen the status reports, for tests that tap on them.
        var project: [[Double]] = []
        /// `-catalogSource <url>`: the address of the desktop's share.
        var catalogSource: String?
        /// `-serverSource <url>`: the address of the map package server.
        var serverSource: String?
        /// `-replayGPX <path>`: the points of this GPX file stand in for the GPS.
        var replayGPX: String?
        /// `-replaySpeed <n>`: how many times as fast as recorded (10 without it).
        var replaySpeed: Double?
        /// `-route <lat>,<lon>;<lat>,<lon>`: a route to plan at the start.
        var route: [[Double]] = []
        /// `-failPlansAfter <n>`: after `n` computed routes, every computation
        /// fails as a whole, as with a broken engine.
        var failPlansAfter: Int?
        /// `-media-fakes`: camera, microphone, photo library and speech
        /// recognition are stand-ins, as the simulator has none of them.
        var mediaFakes = false
        /// `-pairCode <code>`: pairs with Base at the start, as if the code was scanned.
        var pairCode: String?
        /// `-largePhoto`: the stand-in camera takes a photo of several MiB.
        var largePhoto = false
        /// `-slowSend <seconds>`: each progress of a send is held that long, so that a test can cancel.
        var slowSend: TimeInterval = 0
        /// `-fakeHeading <degrees>`: the compass always points there, as the simulator has none.
        var fakeHeading: Double?
        /// `-messageFakes`: the messages come from an in-memory stand-in (`MessageCalls.fake()`)
        /// with two contacts and one conversation, signed in, without a server.
        var messageFakes = false
        /// `-messageAttachmentFakes`: as `-messageFakes`, with a second conversation with
        /// pictures, places, routes and tours.
        var messageAttachmentFakes = false
        /// `-liveFakes`: as `-messageFakes`, and `kim` sends the live position; the own one
        /// runs without a server.
        var liveFakes = false
        /// `-callFakes`: as `-messageFakes`, and whoever is called rings and takes the call,
        /// without a server and without sound.
        var callFakes = false
        /// `-callFakeIncoming`: as `-callFakes`, and `kim` calls a second after the start.
        var callFakeIncoming = false

        /// `-accountFake`: the page "Konto" shows an account as signed in, without a server.
        var accountFake = false

        init(arguments: [String] = ProcessInfo.processInfo.arguments) {
            guard arguments.contains("-selftest") else { return }
            selftest = true
            // Wiping the data is for the UI tests only, never for a released app.
            #if DEBUG
            resetData = arguments.contains("-resetData")
            mediaFakes = arguments.contains("-media-fakes")
            largePhoto = arguments.contains("-largePhoto")
            accountFake = arguments.contains("-accountFake")
            messageAttachmentFakes = arguments.contains("-messageAttachmentFakes")
            liveFakes = arguments.contains("-liveFakes")
            callFakeIncoming = arguments.contains("-callFakeIncoming")
            callFakes = callFakeIncoming || arguments.contains("-callFakes")
            messageFakes = liveFakes || messageAttachmentFakes || callFakes || arguments.contains("-messageFakes")
            if let flag = arguments.firstIndex(of: "-pairCode"), flag + 1 < arguments.count {
                pairCode = arguments[flag + 1]
            }
            if let flag = arguments.firstIndex(of: "-slowSend"), flag + 1 < arguments.count {
                slowSend = TimeInterval(arguments[flag + 1]) ?? 0
            }
            if let flag = arguments.firstIndex(of: "-importFixture"), flag + 1 < arguments.count {
                importFixture = arguments[flag + 1]
            }
            if let flag = arguments.firstIndex(of: "-catalogSource"), flag + 1 < arguments.count {
                catalogSource = arguments[flag + 1]
            }
            if let flag = arguments.firstIndex(of: "-serverSource"), flag + 1 < arguments.count {
                serverSource = arguments[flag + 1]
            }
            if let flag = arguments.firstIndex(of: "-replayGPX"), flag + 1 < arguments.count {
                replayGPX = arguments[flag + 1]
            }
            if let flag = arguments.firstIndex(of: "-fakeHeading"), flag + 1 < arguments.count {
                fakeHeading = Double(arguments[flag + 1])
            }
            if let flag = arguments.firstIndex(of: "-replaySpeed"), flag + 1 < arguments.count {
                replaySpeed = Double(arguments[flag + 1])
            }
            if let flag = arguments.firstIndex(of: "-startZoom"), flag + 1 < arguments.count {
                startZoom = Double(arguments[flag + 1])
            }
            let places = { (text: String) in
                text.split(separator: ";").map { $0.split(separator: ",").compactMap { Double($0) } }
                    .filter { $0.count == 2 }
            }
            if let flag = arguments.firstIndex(of: "-startCenter"), flag + 1 < arguments.count {
                startCenter = places(arguments[flag + 1]).first
            }
            if let flag = arguments.firstIndex(of: "-project"), flag + 1 < arguments.count {
                project = places(arguments[flag + 1])
            }
            if let flag = arguments.firstIndex(of: "-route"), flag + 1 < arguments.count {
                route = places(arguments[flag + 1])
            }
            if let flag = arguments.firstIndex(of: "-failPlansAfter"), flag + 1 < arguments.count {
                failPlansAfter = Int(arguments[flag + 1])
            }
            #endif
        }
    }

    /// When the app started, for the measurements of the self-test.
    static let launched = Date()

    struct Ready {
        let options: Options
        let host: CoreHost
        let engine: ValhallaMobileEngine
        let regions: [RegionSummary]
        let bounds: [Double]?
        /// The attribution of the map data of the active regions.
        let attribution: [String]
        /// One line per package that could not be installed.
        let failedImports: [String]
        /// How long checking and moving the regions to import took.
        let importSeconds: TimeInterval
    }

    /// Blocking: checks and moves the files of the regions to import.
    static func run(options: Options = Options()) throws -> Ready {
        let files = FileManager.default
        let data = try CoreHost.dataDirectory()
        let documents = try CoreHost.documentsDirectory()
        if options.resetData {
            MapController.resetLook()
            RecordingController.resetSettings()
            MediaController.resetSettings()
            RoutePresets.resetSettings()
            PlanController.resetSettings()
            try? files.removeItem(at: data)
            try? files.removeItem(at: documents.appendingPathComponent("Import"))
        }
        // Only now, after `-resetData`: opening creates the database.
        let host = try CoreHost.shared.get()
        TransferController.excludeOutboxFromBackup(host.core)
        let engine = ValhallaMobileEngine()
        host.core.setValhallaEngine(engine: engine)
        if let source = options.catalogSource {
            _ = try host.core.setCatalogSource(source: source)
        }
        if let source = options.serverSource {
            _ = try host.core.setServerSource(source: source)
        }
        if let fixture = options.importFixture {
            let source = URL(fileURLWithPath: fixture)
            try files.createDirectory(at: host.importDirectory, withIntermediateDirectories: true)
            try files.copyItem(at: source, to: host.importDirectory.appendingPathComponent(source.lastPathComponent))
        }

        let importStarted = Date()
        let failed = host.importPendingRegions().compactMap { result -> String? in
            guard case .failed(let folder, _, let message) = result else { return nil }
            return "Import von „\(folder)“ fehlgeschlagen: \(message)"
        }
        let importSeconds = Date().timeIntervalSince(importStarted)
        let overview = try host.core.overview()
        TileURLProtocol.install(core: host.core)
        return Ready(
            options: options, host: host, engine: engine, regions: overview.regions, bounds: overview.bounds,
            attribution: overview.attribution, failedImports: failed, importSeconds: importSeconds)
    }
}
