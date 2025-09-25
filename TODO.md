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
- Add hash cache - otherwise we recalculate them a lot.
  NOTE: Cache added - the only thing left to do is filter out
  already known files before we hash them.
- Deduplication of ROMs needed (I think it worked, but now is broken)
- It would be nice to have a file called "game-info.txt" in every profile
  with the game's title.
  Or maybe info.json with hash and other stuff?
