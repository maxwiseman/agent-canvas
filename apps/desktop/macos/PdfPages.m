// Render bounded page previews off-process. The project retains the original
// PDF once, so the agent can also read the actual text and diagrams.
#import <AppKit/AppKit.h>
#import <PDFKit/PDFKit.h>

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc != 2) return 1;
        NSString *dir = [NSString stringWithUTF8String:argv[1]];
        NSURL *url = [NSURL fileURLWithPath:[dir stringByAppendingPathComponent:@"source.pdf"]];
        PDFDocument *doc = [[PDFDocument alloc] initWithURL:url];
        if (!doc || doc.isLocked || !doc.pageCount) return 1;
        if (doc.pageCount > 128) return 2;
        NSUInteger total = 0;
        CGFloat edge = MIN(1600, sqrt(80000000.0 / doc.pageCount));
        for (NSUInteger i = 0; i < doc.pageCount; i++) {
            @autoreleasepool {
                PDFPage *page = [doc pageAtIndex:i];
                NSRect rect = [page boundsForBox:kPDFDisplayBoxCropBox];
                if (NSIsEmptyRect(rect)) return 1;
                CGFloat scale = edge / MAX(rect.size.width,rect.size.height);
                NSSize size = NSMakeSize(MAX(1,round(rect.size.width*scale)), MAX(1,round(rect.size.height*scale)));
                if (page.rotation % 180) size = NSMakeSize(size.height,size.width);
                NSImage *image = [page thumbnailOfSize:size forBox:kPDFDisplayBoxCropBox];
                NSBitmapImageRep *bitmap = [NSBitmapImageRep imageRepWithData:image.TIFFRepresentation];
                NSData *data = [bitmap representationUsingType:NSBitmapImageFileTypeJPEG
                      properties:@{NSImageCompressionFactor:@0.93}];
                total += data.length;
                if (total > 64 * 1024 * 1024) return 2;
                NSString *name = [NSString stringWithFormat:@"%lu.jpg",(unsigned long)i];
                if (![data writeToFile:[dir stringByAppendingPathComponent:name] atomically:YES]) return 1;
            }
        }
        printf("%lu",(unsigned long)doc.pageCount);
    }
    return 0;
}
