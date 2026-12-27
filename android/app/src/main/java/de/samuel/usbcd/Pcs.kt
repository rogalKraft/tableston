package de.samuel.usbcd

/**
 * The computers this tablet belongs to. One of them is the chosen one and gets in; the others are
 * told that the tablet is with somebody else (Bridge.kt), until they are chosen.
 *
 * Kept as text, a line for each: easy to test, and nothing in it holds a tab or a line end.
 */
data class Pc(
    val key: String,
    val name: String = "",
    /** Address and certificate of its panel */
    val url: String = "",
    val pin: String = "",
    /** The session of the panel there, kept while another PC is the chosen one */
    val cookies: String = "",
    val icon: String = "",
    val color: String = "",
) {
    /** What the page of the panel sees instead of the key */
    val id: String get() = Device.appId("pc", key)

    companion object {
        private fun clean(s: String) = s.filter { it >= ' ' }

        fun write(all: List<Pc>): String = all.joinToString("\n") { p ->
            listOf(p.key, p.name, p.url, p.pin, p.cookies, p.icon, p.color).joinToString("\t") { clean(it) }
        }

        fun read(text: String): List<Pc> = text.lines().mapNotNull { line ->
            val f = line.split('\t')
            if (f[0].isEmpty()) return@mapNotNull null
            fun at(i: Int) = f.getOrElse(i) { "" }
            Pc(f[0], at(1), at(2), at(3), at(4), at(5), at(6))
        }

        /** Changes the PC with this key, or adds it. */
        fun change(all: List<Pc>, key: String, how: (Pc) -> Pc): List<Pc> =
            if (all.any { it.key == key }) all.map { if (it.key == key) how(it) else it } else all + how(Pc(key))
    }
}