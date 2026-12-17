# Fan Controller

## Windows USB connection

The background service implements the controller protocol in user space. On
Windows it uses the built-in WinUSB driver for USB access; the firmware advertises
WinUSB through Microsoft OS 2.0 descriptors so Windows can install it
automatically. Flash the current firmware and reconnect the controller after
updating it. If Device Manager still reports Code 28, Windows may have cached
an earlier failed installation: uninstall the Fan Controller device in Device
Manager, disconnect it, and reconnect it to retry driver installation.

The service expects USB VID `1209` and PID `0001`. If the driver still does not
install, check Device Manager and the Windows device installation logs rather
than assuming the service can access a device with no driver bound.