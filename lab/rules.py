# What the small one may answer at all: one mood, a few words, and at most one thing to do.
RULES = r'''
root ::= "[mood " mood "] " say (" " tag)?
mood ::= "happy" | "laugh" | "love" | "smug" | "sad" | "worried" | "surprised" | "sleepy" | "annoyed" | "proud" | "neutral"
say ::= first rest
first ::= [a-z0-9]
rest ::= [a-z0-9 ,.'?!:;%-]{1,220}
tag ::= "[pc " pc "]" | "[remind " [0-9]{1,3} ("m" | "h") " | " words "]" | "[focus " [0-9]{1,3} "]" | "[write " words "]" | "[do " ("dance" | "nap" | "hop" | "come") "]" | "[remember " words "]"
pc ::= ("open " | "find " | "turn on " | "turn off ") words | "skip" | "pause" | "play" | "volume " [0-9]{1,3} | "brighter" | "darker" | "screenshot"
words ::= [a-z0-9 .'@-]{2,160}
'''
