# Numerical Advisories

A list, published by the maintainer with each release, of defects found in PrismStatistics's numbers: which analyses and which of their versions each affects, how, and what to do. PrismStatistics marks the results in your project that an advisory names.

## When to use it
- Before submitting or publishing results made with an older version.
- When an instructor or a colleague says an advisory has been published.

## How to use it
Choose **Help › Numerical Advisories**, then **Check the newest list**. PrismStatistics downloads the list from the project's newest release on github.com (the request carries nothing about your work) and checks that it is signed with the maintainer's key, the same key that signs updates; a list whose signature doesn't check out is refused. Without a connection, download `advisories.json` and `advisories.json.sig` from the releases page on another computer, put them side by side, and choose **Open a saved list…**.

The window lists every advisory: its number and title, the analysis and its method versions, the PrismStatistics versions affected, the version that fixed it, what went wrong and what to do. Each result in the open project that an advisory names is marked under its heading, and the mark goes into exports with it. Usually the remedy is to run the result again in a version that has the fix: the new result has the fixed method version, and no mark.

## Notes
- Each result records its method and the method's version, and a fix always gives a method a new version, so an advisory names exactly the results it is about.
- The list is kept for this session only; check again in a new session.
- In a web browser (the test server) a file can be opened, but its signature can't be checked, and its marks say so.
