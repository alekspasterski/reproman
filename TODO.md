- Auto scan most probable ROM dirs
- Refactor the code so that it makes more sense/get rid of unused stuff
- Test the entire thing. Test, test, test.
- Finish the retro theme.
- Implement the "Settings and Utilities" section.
- Text wrapping in the central panel in profiles screen? Or vertical scrolling.
  Make sure touch works for scrolling, too.
- Onboarding?
- More animations?
- In fact, most likely a lot of stuff should be threaded. Great.
- Modal with a progress bar when stuff is being hashed. We hash stuff when we
  scan a rom dir (I think? That's how it should work).
- It would be nice to have a file called "game-info.txt" in every profile
  with the game's title.
  Or maybe info.json with hash and other stuff?
- Rescan ROMs after new ROM dir is added
- Implement behaviour in case we cannot detect a Retroarch instancoe
- Need to adjust flatpak FS permisssions (probs will need host)
- Remove '.bin' files for now - too much trouble
- This means that I absoluitely need to handle empty dirs gracefully - they are expected.
- Multithreaded rom scan?
- Robust retroarch.sh handling
- I *may* have to implement a controller friendly folder picket. Yeah...
  Or at least search for ROM dirs automagically.
  
Done:
- Fixed: duplicate ROMs were hidden instead of shown once (UI dedup now prefers entries with Steam shortcuts)
