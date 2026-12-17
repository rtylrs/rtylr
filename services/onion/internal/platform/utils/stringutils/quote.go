package stringutils

import (
	"strings"
	"unicode"
)

// doubleQuotes are the marks that could be read as the end of quoted text: the
// double quotes of every script, and the signs that look like one.
const doubleQuotes = "\"“”„‟«»＂″‶ʺ˝ˮ״❝❞〝〞〟"

// Quote puts text on one line between quote marks, for a sentence a person
// reads. Text longer than maxRunes ends in "...". Text with double quotes of
// its own stands between « and », which it then does not contain, so it always
// shows where it ends and an inch sign stays an inch sign. Marks that change
// the reading direction are dropped, so they cannot reorder the sentence.
func Quote(text string, maxRunes int) string {
	text = strings.Map(func(r rune) rune {
		switch {
		case unicode.IsSpace(r), unicode.IsControl(r):
			return ' '
		case unicode.Is(unicode.Bidi_Control, r):
			return -1
		}
		return r
	}, text)
	text = strings.Join(strings.Fields(text), " ")
	if runes := []rune(text); len(runes) > maxRunes {
		text = strings.TrimSpace(string(runes[:maxRunes])) + "..."
	}
	if strings.ContainsAny(text, doubleQuotes) || strings.Contains(text, "''") {
		return "«" + strings.NewReplacer("«", `"`, "»", `"`).Replace(text) + "»"
	}
	return `"` + text + `"`
}
