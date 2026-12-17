package de.zeibig.zerogrid.trail.core

import de.zeibig.zerogrid.core.CoreException
import de.zeibig.zerogrid.core.RegionSummary
import java.io.File
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class CoreHostTest {
    @get:Rule val folder = TemporaryFolder()
    private fun host() = CoreHost(folder.newFolder("outdoor"), UnconfinedTestDispatcher())

    @Test fun opensAnEmptyCore() {
        assertEquals(emptyList<RegionSummary>(), host().core.overview().regions)
    }

    @Test fun installsTheFixtureRegion() {
        val pkg = folder.newFolder("pkg")
        File("../../../fixtures/regions/mini").copyRecursively(pkg, overwrite = true)
        val host = host()
        assertEquals("mini", host.core.installLocalRegion(pkg.path).id)
        assertTrue(host.routingTiles("mini").endsWith("/regions/mini/routing.tar"))
    }

    @Test fun describesACoreErrorByItsReason() {
        val error = assertThrows(CoreException.Failed::class.java) { host().core.tile("nonsense") }
        assertEquals("tile_path", error.code)
        assertEquals("not a tile path: nonsense", describe(error))
    }
}
