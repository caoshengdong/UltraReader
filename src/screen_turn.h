#pragma once

namespace ultrareader {

// How far the system itself has turned the picture on the display that holds a point of the
// desktop: degrees clockwise on the panel, 0, 90, 180 or 270. It is the angle the reader would
// have turned the interface by on a display that the system does not turn. 0 where the system
// does not tell.
int systemScreenTurn(double x, double y);

} // namespace ultrareader
