package dev.trek.mobile.model

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.update

/**
 * The threads something was typed in here and left unsent: their rows have a pencil, as the
 * computer's own list marks what was left there. Not while a message is on its way.
 */
class Unsent(private val kept: StateFlow<Set<String>>) {
    /** How many messages are on their way, by thread. */
    private val sending = MutableStateFlow<Map<String, Int>>(emptyMap())

    /** It says something as a draft starts and ends, not with every letter, so typing never redraws the list. */
    val threads: Flow<Set<String>> = combine(kept, sending) { k, s -> k - s.keys }.distinctUntilChanged()

    val now: Set<String> get() = kept.value - sending.value.keys

    fun began(key: String) = sending.update { it + (key to (it[key] ?: 0) + 1) }

    fun ended(key: String) = sending.update {
        val left = (it[key] ?: 0) - 1
        if (left > 0) it + (key to left) else it - key
    }
}
