// syphon_check: whether a Syphon server's frames arrive, without a VJ app (built by tools/fetch_syphon.sh into
// target/syphon/syphon_check). Syphon's own directory and Metal client, as Resolume or VDMX would use them.
//   syphon_check list [seconds]                       the servers announced within so many seconds (default 2)
//   syphon_check receive <name> <out.png> [seconds] [wait]
//                                                     the server of that name (waited for up to wait seconds, default
//                                                     20), its frames counted for so many seconds (default 3): their
//                                                     rate, size, a few pixels, the last one saved as a PNG
//   syphon_check selftest <out.png> [width height]    a known picture published and received in this process: the
//                                                     framework's own check (its shaders compiled at run time, the
//                                                     way up, the colors) and the GPU time of a publish of that size
//                                                     (default 320x180) with nothing else on the GPU
//   syphon_check compare <a.png> <b.png>              how far two pictures of the same size differ (a received frame
//                                                     beside Godot's own picture of it): the mean and most of any
//                                                     channel (0-255), the share of pixels off by more than 2
// Exits 0 if what was asked for was there, else 1.

#import <Cocoa/Cocoa.h>
#import <ImageIO/ImageIO.h>
#import <IOSurface/IOSurface.h>
#import <Metal/Metal.h>
#import <Syphon/Syphon.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <stdatomic.h>

/// The run loop turned for so long: the directory hears of servers through distributed notifications on it
static void spin(double seconds)
{
    NSDate *until = [NSDate dateWithTimeIntervalSinceNow:seconds];
    while ([until timeIntervalSinceNow] > 0)
    {
        [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
    }
}

/// A received frame's pixels (BGRA8, as Syphon's surfaces are) read straight from its IOSurface: a few printed (RGBA,
/// 0-255) and the picture saved as a PNG, alpha left out (a scene's alpha says nothing of what it looks like)
static BOOL save_frame(id<MTLTexture> frame, NSString *path)
{
    IOSurfaceRef surface = frame.iosurface;
    if (surface == NULL)
    {
        printf("the frame has no IOSurface\n");
        return NO;
    }
    IOSurfaceLock(surface, kIOSurfaceLockReadOnly, NULL);
    size_t width = IOSurfaceGetWidth(surface), height = IOSurfaceGetHeight(surface);
    size_t row = IOSurfaceGetBytesPerRow(surface);
    const uint8_t *bytes = IOSurfaceGetBaseAddress(surface);
    struct { const char *name; size_t x, y; } spots[] = {
        {"top left", width / 8, height / 8}, {"top right", width * 7 / 8, height / 8},
        {"middle", width / 2, height / 2},
        {"bottom left", width / 8, height * 7 / 8}, {"bottom right", width * 7 / 8, height * 7 / 8},
    };
    for (size_t i = 0; i < sizeof(spots) / sizeof(spots[0]); i++)
    {
        const uint8_t *p = bytes + spots[i].y * row + spots[i].x * 4;
        printf("pixel %s (%zu, %zu): RGBA %d %d %d %d\n", spots[i].name, spots[i].x, spots[i].y, p[2], p[1], p[0], p[3]);
    }
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef context = CGBitmapContextCreate((void *)bytes, width, height, 8, row, space,
                                                 kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little);
    CGImageRef image = CGBitmapContextCreateImage(context);
    IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
    CGImageDestinationRef out = CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path],
                                                                (__bridge CFStringRef)UTTypePNG.identifier, 1, NULL);
    CGImageDestinationAddImage(out, image, NULL);
    BOOL written = CGImageDestinationFinalize(out);
    CFRelease(out);
    CGImageRelease(image);
    CGContextRelease(context);
    CGColorSpaceRelease(space);
    printf("%s %s\n", written ? "saved" : "NOT saved", path.UTF8String);
    return written;
}

/// The server of that name (any application's), waited for up to so many seconds
static NSDictionary *find_server(NSString *name, double seconds)
{
    SyphonServerDirectory *directory = [SyphonServerDirectory sharedDirectory];
    NSDate *until = [NSDate dateWithTimeIntervalSinceNow:seconds];
    do
    {
        NSArray *found = [directory serversMatchingName:name appName:nil];
        if (found.count > 0)
        {
            return found.firstObject;
        }
        spin(0.1);
    } while ([until timeIntervalSinceNow] > 0);
    return nil;
}

/// A server's frames counted for so many seconds, the last one saved
static int receive(NSDictionary *description, NSString *path, double seconds)
{
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    __block atomic_int frames = 0;
    SyphonMetalClient *client = [[SyphonMetalClient alloc] initWithServerDescription:description device:device
        options:nil newFrameHandler:^(SyphonMetalClient *c) { atomic_fetch_add(&frames, 1); }];
    if (client == nil || !client.isValid)
    {
        printf("no client for the server\n");
        return 1;
    }
    // (the first frame can take a moment: the server publishes on its next frame after the client connects)
    NSDate *until = [NSDate dateWithTimeIntervalSinceNow:5.0];
    while (atomic_load(&frames) == 0 && [until timeIntervalSinceNow] > 0)
    {
        spin(0.02);
    }
    if (atomic_load(&frames) == 0)
    {
        printf("no frame came in 5 s\n");
        [client stop];
        return 1;
    }
    atomic_store(&frames, 0);
    NSDate *start = [NSDate date];
    spin(seconds);
    double took = -[start timeIntervalSinceNow];
    int counted = atomic_load(&frames);
    id<MTLTexture> frame = [client newFrameImage];
    printf("received %d frames in %.2f s (%.1f a second)\n", counted, took, counted / took);
    if (frame == nil)
    {
        printf("no frame to read\n");
        [client stop];
        return 1;
    }
    printf("frame: %lu x %lu, pixel format %lu (80: BGRA8Unorm)\n", (unsigned long)frame.width,
           (unsigned long)frame.height, (unsigned long)frame.pixelFormat);
    BOOL saved = save_frame(frame, path);
    [client stop];
    return counted > 0 && saved ? 0 : 1;
}

/// A picture that tells the way up and the channels apart: red on top, green at the bottom left, blue at the bottom
/// right, a white middle, published from an RGBA8 texture (Syphon's draw, its shaders, not its plain copy)
static int selftest(NSString *path, NSUInteger width, NSUInteger height)
{
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    MTLTextureDescriptor *descriptor = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                                          width:width height:height
                                                                                      mipmapped:NO];
    descriptor.usage = MTLTextureUsageShaderRead;
    id<MTLTexture> texture = [device newTextureWithDescriptor:descriptor];
    uint8_t *pixels = malloc(width * height * 4);
    for (NSUInteger y = 0; y < height; y++)
    {
        for (NSUInteger x = 0; x < width; x++)
        {
            uint8_t *p = pixels + (y * width + x) * 4;
            BOOL middle = x > width * 3 / 8 && x < width * 5 / 8 && y > height * 3 / 8 && y < height * 5 / 8;
            uint8_t r = middle || y < height / 2 ? 255 : 0;
            uint8_t g = middle || (y >= height / 2 && x < width / 2) ? 255 : 0;
            uint8_t b = middle || (y >= height / 2 && x >= width / 2) ? 255 : 0;
            p[0] = r; p[1] = g; p[2] = b; p[3] = 255;
        }
    }
    [texture replaceRegion:MTLRegionMake2D(0, 0, width, height) mipmapLevel:0 withBytes:pixels bytesPerRow:width * 4];
    free(pixels);
    SyphonMetalServer *server = [[SyphonMetalServer alloc] initWithName:@"syphon_check self test" device:device
                                                                options:nil];
    if (server == nil)
    {
        printf("the server didn't start (its shaders?)\n");
        return 1;
    }
    id<MTLCommandQueue> queue = [device newCommandQueue];
    NSDictionary *description = server.serverDescription;
    __block BOOL running = YES;
    __block atomic_int timed = 0;
    __block _Atomic double gpu = 0.0;
    // (published at 60 Hz on a timer of the run loop, as an app's frames would come)
    NSTimer *timer = [NSTimer scheduledTimerWithTimeInterval:1.0 / 60.0 repeats:YES block:^(NSTimer *t) {
        if (!running) return;
        id<MTLCommandBuffer> buffer = [queue commandBuffer];
        [server publishFrameTexture:texture onCommandBuffer:buffer imageRegion:NSMakeRect(0, 0, width, height)
                            flipped:NO];
        [buffer addCompletedHandler:^(id<MTLCommandBuffer> done) {
            gpu += done.GPUEndTime - done.GPUStartTime;
            atomic_fetch_add(&timed, 1);
        }];
        [buffer commit];
    }];
    int code = receive(description, path, 1.0);
    printf("publish's GPU time at %lux%lu: %.3f ms (mean of %d)\n", (unsigned long)width, (unsigned long)height,
           1000.0 * gpu / (atomic_load(&timed) > 0 ? atomic_load(&timed) : 1), atomic_load(&timed));
    running = NO;
    [timer invalidate];
    [server stop];
    return code;
}

/// A PNG's pixels as RGBA8 in sRGB (drawn into a bitmap of that layout, whatever the file's own), or NULL
static uint8_t *load_rgba(NSString *path, size_t *width, size_t *height)
{
    CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path], NULL);
    if (source == NULL)
    {
        return NULL;
    }
    CGImageRef image = CGImageSourceCreateImageAtIndex(source, 0, NULL);
    CFRelease(source);
    if (image == NULL)
    {
        return NULL;
    }
    *width = CGImageGetWidth(image);
    *height = CGImageGetHeight(image);
    uint8_t *pixels = calloc(*width * *height, 4);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef context = CGBitmapContextCreate(pixels, *width, *height, 8, *width * 4, space,
                                                 kCGImageAlphaNoneSkipLast | kCGBitmapByteOrder32Big);
    CGContextDrawImage(context, CGRectMake(0, 0, *width, *height), image);
    CGContextRelease(context);
    CGColorSpaceRelease(space);
    CGImageRelease(image);
    return pixels;
}

static int compare(NSString *a, NSString *b)
{
    size_t wa = 0, ha = 0, wb = 0, hb = 0;
    uint8_t *pa = load_rgba(a, &wa, &ha), *pb = load_rgba(b, &wb, &hb);
    if (pa == NULL || pb == NULL || wa != wb || ha != hb)
    {
        printf("not comparable: %zux%zu and %zux%zu\n", wa, ha, wb, hb);
        return 1;
    }
    double sum = 0.0;
    int most = 0;
    size_t off = 0;
    for (size_t i = 0; i < wa * ha; i++)
    {
        int worst = 0;
        for (int c = 0; c < 3; c++)
        {
            int d = abs((int)pa[i * 4 + c] - (int)pb[i * 4 + c]);
            sum += d;
            worst = d > worst ? d : worst;
        }
        most = worst > most ? worst : most;
        off += worst > 2;
    }
    printf("%zux%zu: mean difference %.3f, most %d, %.3f%% of pixels off by more than 2\n", wa, ha,
           sum / (wa * ha * 3), most, 100.0 * off / (wa * ha));
    free(pa);
    free(pb);
    return 0;
}

int main(int argc, const char *argv[])
{
    @autoreleasepool
    {
        if (argc >= 2 && strcmp(argv[1], "list") == 0)
        {
            double seconds = argc >= 3 ? atof(argv[2]) : 2.0;
            SyphonServerDirectory *directory = [SyphonServerDirectory sharedDirectory];
            spin(seconds);
            NSArray *servers = directory.servers;
            printf("%lu servers\n", (unsigned long)servers.count);
            for (NSDictionary *server in servers)
            {
                printf("server \"%s\" of %s (%s)\n", [server[SyphonServerDescriptionNameKey] UTF8String],
                       [server[SyphonServerDescriptionAppNameKey] UTF8String],
                       [server[SyphonServerDescriptionUUIDKey] UTF8String]);
            }
            return servers.count > 0 ? 0 : 1;
        }
        if (argc >= 4 && strcmp(argv[1], "receive") == 0)
        {
            NSString *name = @(argv[2]);
            double seconds = argc >= 5 ? atof(argv[4]) : 3.0;
            double wait = argc >= 6 ? atof(argv[5]) : 20.0;
            NSDictionary *description = find_server(name, wait);
            if (description == nil)
            {
                printf("no server named \"%s\" in %.0f s\n", argv[2], wait);
                return 1;
            }
            printf("found \"%s\" of %s\n", argv[2], [description[SyphonServerDescriptionAppNameKey] UTF8String]);
            return receive(description, @(argv[3]), seconds);
        }
        if (argc >= 3 && strcmp(argv[1], "selftest") == 0)
        {
            NSUInteger width = argc >= 5 ? (NSUInteger)atoi(argv[3]) : 320;
            NSUInteger height = argc >= 5 ? (NSUInteger)atoi(argv[4]) : 180;
            return selftest(@(argv[2]), width, height);
        }
        if (argc >= 4 && strcmp(argv[1], "compare") == 0)
        {
            return compare(@(argv[2]), @(argv[3]));
        }
        fprintf(stderr, "syphon_check list [seconds] | receive <name> <out.png> [seconds] [wait] | selftest <out.png> [width height] | "
                        "compare <a.png> <b.png>\n");
        return 2;
    }
}
