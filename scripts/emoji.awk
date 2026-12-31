# Makes the list for the emoji picker from the data of Unicode:
# awk -f emoji.awk annotations/en.xml emoji-test.txt > emoji.txt
# Runs with LC_ALL=C, so every letter is a byte.
function plain(s) { gsub(/\357\270\217/, "", s); return s }
FNR == NR {
    if ($0 ~ /<annotation cp="/ && $0 !~ /type="tts"/) {
        cp = $0; sub(/.*cp="/, "", cp); sub(/".*/, "", cp)
        words = $0; sub(/^[^>]*>/, "", words); sub(/<.*/, "", words)
        gsub(/&amp;/, "\\&", words); gsub(/ \| /, " ", words)
        also[plain(cp)] = words
    }
    next
}
/^# group: / { sub(/^# group: /, ""); if ($0 != "Component") print "@" $0; next }
# Skin tones would fill most of the list.
/; fully-qualified/ && !/skin tone/ {
    sub(/^[^#]*# /, "")
    emoji = $1
    name = $0; sub(/^[^ ]+ E[0-9.]+ /, "", name)
    print emoji "\t" name "\t" also[plain(emoji)]
}
