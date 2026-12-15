package io.arugula.app

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The Acknowledgements' files as scripts/native-notices writes them (Arugula #2193); the iPhone's PushTests/notices.swift checks the same. */
class NoticesReadTest {
    private val file = """
        # A title
        # inputs: abc

        ## MIT License

        - anyhow	1.0.98	https://github.com/dtolnay/anyhow
        - Ghostty (libghostty-vt)		https://github.com/ghostty-org/ghostty

            MIT License

            Copyright (c) 2024
        - not a package, the text's own line

        ## Apache License 2.0

        - androidx.activity:activity	1.13.0	https://developer.android.com/jetpack/androidx/releases/activity

                                         Apache License
    """.trimIndent()

    @Test fun aPackageALineUnderItsLicence() {
        val n = NoticesRead.parse(file)
        assertEquals(listOf("anyhow", "Ghostty (libghostty-vt)", "androidx.activity:activity"), n.map { it.name })
        assertEquals(Notice("anyhow", "1.0.98", "https://github.com/dtolnay/anyhow", "MIT License", "MIT License\n\nCopyright (c) 2024"), n[0])
        assertEquals("", n[1].version)
        assertEquals(n[0].text, n[1].text)
        assertEquals("Apache License 2.0", n[2].licence)
        assertEquals("                             Apache License", n[2].text)
    }

    @Test fun aFileOfNoPackagesHasNone() {
        assertTrue(NoticesRead.parse("# inputs: abc\n").isEmpty())
    }

    @Test fun theAppsOwnFiles() {
        val dir = File("src/main/assets/notices")
        val all = NoticesRead.load { f -> dir.resolve(f).takeIf { it.exists() }?.readText() }
        assertTrue("rustls, from the core", all.any { it.name == "rustls" && it.text.contains("Apache License") })
        assertTrue("AndroidX, from Gradle", all.any { it.name.startsWith("androidx.") })
        assertTrue("the fonts", all.any { it.licence == "SIL Open Font License 1.1" })
        // A Google artifact keeps its SDK terms, and lists what it builds in
        // from its AAR's third_party_licenses, each with its text (#2196).
        assertTrue("Play services' own terms", all.any { it.name == "com.google.android.gms:play-services-basement" && it.licence == "Android Software Development Kit License" })
        val bundled = all.filter { it.name.endsWith(" (in play-services-basement)") }
        assertTrue("what play-services-basement builds in", bundled.any { it.name == "Kotlin (in play-services-basement)" })
        assertTrue("each with its full text", bundled.all { it.text.lines().size > 10 })
        assertTrue("every one has a licence and its text", all.all { it.licence.isNotEmpty() && it.text.isNotEmpty() })
    }
}
