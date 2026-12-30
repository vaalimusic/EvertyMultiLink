package ru.everty.multilink.core

import org.junit.Assert.*
import org.junit.Test
import ru.everty.multilink.model.CustomRule

class YoutubeRoutesTest {
    private val domains = YoutubeRoutes.parseDomains("# comment\nyoutube.com\ngooglevideo.com\nytimg.com\n")

    @Test
    fun templateIncludesVideoAndImagesAndIsIdempotent() {
        val existing = listOf(
            CustomRule(pattern = "googlevideo.com", type = "DOMAIN-SUFFIX", action = "DIRECT"),
            CustomRule(pattern = "example.com", type = "DOMAIN-SUFFIX", action = "DIRECT")
        )
        val once = YoutubeRoutes.addTemplate(existing, "PROXY", domains)
        val twice = YoutubeRoutes.addTemplate(once, "PROXY", domains)
        assertEquals(once.map { it.pattern }, twice.map { it.pattern })
        assertEquals(1, once.count { it.pattern == "googlevideo.com" })
        assertEquals("PROXY", once.single { it.pattern == "googlevideo.com" }.action)
        assertEquals("DIRECT", once.single { it.pattern == "example.com" }.action)
        assertTrue(once.any { it.pattern == "ytimg.com" })
        assertFalse(YoutubeRoutes.matches(CustomRule(pattern = "notyoutube.com", type = "DOMAIN-SUFFIX"), domains))
    }

    @Test
    fun rejectAndDirectDoNotFallThroughToProxy() {
        assertEquals("DOMAIN-SUFFIX,youtube.com,REJECT",
            CustomRule(pattern = "youtube.com", type = "DOMAIN-SUFFIX", action = "REJECT").toMihomoRule())
        assertEquals("DOMAIN-SUFFIX,youtube.com,DIRECT",
            CustomRule(pattern = "youtube.com", type = "DOMAIN-SUFFIX", action = "DIRECT").toMihomoRule())
        assertEquals("DOMAIN-SUFFIX,youtube.com,YOUTUBE",
            CustomRule(pattern = "youtube.com", type = "DOMAIN-SUFFIX", action = "PROXY").toMihomoRule("YOUTUBE"))
    }
}
