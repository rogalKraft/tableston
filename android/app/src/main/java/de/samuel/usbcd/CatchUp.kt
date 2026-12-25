package de.samuel.usbcd

/**
 * Держит звук вровень с картинкой. Пока связь стоит, звук копится в сетевых буферах, а плеер
 * играет ровно в реальном времени и сам отставание никогда не нагонит. Поэтому: накопилось
 * больше [START_MS] – пропускать куски, пока не останется [STOP_MS]. Слышен один короткий
 * скачок вместо постоянного запаздывания.
 */
class CatchUp {
    private var skipping = false

    /** [waiting] – байты, которые уже пришли, но ещё не сыграны; [bytesPerSecond] – PCM 16 бит. */
    fun skip(waiting: Int, bytesPerSecond: Int): Boolean {
        val ms = waiting * 1000L / bytesPerSecond.coerceAtLeast(1)
        skipping = if (skipping) ms > STOP_MS else ms > START_MS
        return skipping
    }

    companion object {
        const val START_MS = 120L
        const val STOP_MS = 25L
    }
}