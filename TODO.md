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
- Cannot detect (the Flatpak version of?) Retroarch when inside of flatpak
- Need to adjust flatpak FS permisssions
- Remove '.bin' files for now - too much trouble
- My config is being copied into the flatpak??? - YES- because I sync my retroarch saves dirs,
  duh.
- This means that I absoluitely need to handle empty dirs gracefully - they are expected.
- Replace hashing with an optimized unique ID generation
