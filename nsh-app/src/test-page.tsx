// A page picture on its own, for `Reading.test.tsx`: of a page that no document has.
import { mount, signal, Text, View } from "nsh";
import { PageImage } from "ultra-reader-native";

const state = signal("waiting");

mount(() => (
  <View>
    <PageImage testID="page" page={99999} width={100} height={100} style={{ width: 100, height: 100 }}
      onLoad={() => state.set("drawn")} onError={() => state.set("failed")} />
    <Text>{state()}</Text>
  </View>
));
